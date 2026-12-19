//! Corruption safety and seeded PRNG fuzz tests for `RowTapeView`.

use p_opt_c_rowtape::{
    FLAG_HAS_OFFSET_TABLE, FLAG_NAMED, HEADER_LEN, MAGIC_VERSION, RowTapeBuilder, RowTapeView,
    TapeError,
};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Deterministic SplitMix64 PRNG (zero extra dependencies).
struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn gen_range(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next_u64() as usize) % upper
        }
    }

    fn fill_bytes(&mut self, dst: &mut [u8]) {
        for chunk in dst.chunks_mut(8) {
            let bytes = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }
}

fn make_valid_positional(with_offsets: bool) -> Vec<u8> {
    let mut buf = Vec::with_capacity(512);
    let mut b = if with_offsets {
        RowTapeBuilder::positional_in_vec(&mut buf, 7, 8, b"meta-xyz").unwrap()
    } else {
        RowTapeBuilder::positional_compact_in_vec(&mut buf, 7, 8, b"meta-xyz").unwrap()
    };
    b.put_i64(-123_456_789).unwrap();
    b.put_bool(true).unwrap();
    b.put_bool(false).unwrap();
    b.put_null().unwrap();
    b.put_f64(3.141592653589793).unwrap();
    b.put_timestamp_us(1_750_000_000_000_000).unwrap();
    b.put_str("hello-utf8-🦀-世界").unwrap();
    b.put_bytes(&[0x01, 0x02, 0xff, 0xfe, 0x00]).unwrap();
    b.finish().unwrap();
    buf
}

fn make_valid_named(with_offsets: bool) -> Vec<u8> {
    let mut buf = Vec::with_capacity(512);
    let mut b = if with_offsets {
        RowTapeBuilder::named_in_vec(&mut buf, 0, 5, b"named-meta").unwrap()
    } else {
        RowTapeBuilder::named_compact_in_vec(&mut buf, 0, 5, b"named-meta").unwrap()
    };
    b.put_named_i64("user_id", 42).unwrap();
    b.put_named_bool("active", true).unwrap();
    b.put_named_null("deleted_at").unwrap();
    b.put_named_str("email", "alice@example.org").unwrap();
    b.put_named_bytes("sig", &[0xaa, 0xbb, 0xcc]).unwrap();
    b.finish().unwrap();
    buf
}

/// Exercises every read API on an arbitrary untrusted byte slice inside `catch_unwind`,
/// asserting zero panics regardless of frame corruption.
fn exercise_untrusted_no_panic(bytes: &[u8]) -> Result<(), TapeError> {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let view = RowTapeView::parse(bytes)?;
        let _ = view.header();
        let _ = view.meta();
        let cols = view.col_count();

        // Cap per-case random column probing at 64 + edges so pathological 65535-col
        // synthetic headers stay fast while exercising all edge indices.
        let probe_limit = cols.min(64);
        for i in 0..probe_limit {
            let _ = view.column_tag(i);
            let _ = view.column(i);
            if view.is_named() {
                let _ = view.named_column(i);
            }
        }
        if cols > 0 {
            let _ = view.column(cols - 1);
            let _ = view.column(cols); // guaranteed out-of-bounds
        }
        if view.is_named() {
            let _ = view.column_by_name("email");
            let _ = view.iter_named().map(|it| {
                for item in it.take(64) {
                    let _ = item;
                }
            });
        }
        for item in view.iter().take(64) {
            let _ = item;
        }
        view.validate_all()
    }));

    match result {
        Ok(res) => res,
        Err(_) => panic!(
            "RowTapeView panicked on untrusted input of length {}!",
            bytes.len()
        ),
    }
}

#[test]
fn test_fuzz_and_corruption_safety() {
    let pos_valid = make_valid_positional(true);
    let pos_compact = make_valid_positional(false);
    let named_valid = make_valid_named(true);
    let named_compact = make_valid_named(false);

    // Sanity check: all four valid fixtures validate cleanly.
    assert!(exercise_untrusted_no_panic(&pos_valid).is_ok());
    assert!(exercise_untrusted_no_panic(&pos_compact).is_ok());
    assert!(exercise_untrusted_no_panic(&named_valid).is_ok());
    assert!(exercise_untrusted_no_panic(&named_compact).is_ok());

    // ---- 1. Hand-picked deterministic corruption cases ----

    // 1a. Truncated headers (0..16 bytes).
    for len in 0..HEADER_LEN {
        assert!(matches!(
            RowTapeView::parse(&pos_valid[..len]),
            Err(TapeError::TruncatedHeader { actual_len }) if actual_len == len
        ));
    }

    // 1b. Invalid magic/version.
    {
        let mut bad = pos_valid.clone();
        bad[0] ^= 0xFF;
        assert!(matches!(
            RowTapeView::parse(&bad),
            Err(TapeError::InvalidMagic { .. })
        ));
    }

    // 1c. Reserved flag bits set.
    {
        let mut bad = pos_valid.clone();
        bad[2..4].copy_from_slice(&0x0004u16.to_le_bytes());
        assert!(matches!(
            RowTapeView::parse(&bad),
            Err(TapeError::InvalidFlags { flags: 0x0004 })
        ));
    }

    // 1d. Header total_len mismatch (too large and too small).
    {
        let mut bad = pos_valid.clone();
        let wrong_len = (bad.len() as u32) + 1;
        bad[12..16].copy_from_slice(&wrong_len.to_le_bytes());
        assert!(matches!(
            RowTapeView::parse(&bad),
            Err(TapeError::TotalLenMismatch { .. })
        ));
        let truncated = &pos_valid[..pos_valid.len() - 1];
        assert!(matches!(
            RowTapeView::parse(truncated),
            Err(TapeError::TotalLenMismatch { .. })
        ));
    }

    // 1e. Section overflow: header says col_count=1000 inside a 32-byte buffer.
    {
        let mut bad = vec![0u8; 32];
        bad[0..2].copy_from_slice(&MAGIC_VERSION.to_le_bytes());
        bad[2..4].copy_from_slice(&FLAG_HAS_OFFSET_TABLE.to_le_bytes());
        bad[8..10].copy_from_slice(&1000u16.to_le_bytes());
        bad[12..16].copy_from_slice(&32u32.to_le_bytes());
        assert!(matches!(
            RowTapeView::parse(&bad),
            Err(TapeError::SectionOutOfBounds { .. })
        ));
    }

    // 1f. Invalid type tag (8 and 255).
    for bad_tag in [8u8, 42u8, 255u8] {
        let mut bad = pos_valid.clone();
        let tags_start = HEADER_LEN + 8; // meta = "meta-xyz" (8 bytes)
        bad[tags_start + 2] = bad_tag;
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::InvalidTag { column: 2, tag }) if tag == bad_tag
        ));
    }

    // 1g. Out-of-bounds offset in offset table (past payload and u32::MAX).
    for bad_off in [999_999u32, u32::MAX] {
        let mut bad = pos_valid.clone();
        let offsets_start = HEADER_LEN + 8 + 8; // header + meta(8) + tags(8)
        bad[offsets_start..offsets_start + 4].copy_from_slice(&bad_off.to_le_bytes());
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::OffsetOutOfBounds { column: 0, .. })
        ));
    }

    // 1h. Out-of-bounds u32 string length prefix (including u32::MAX checked_add overflow test).
    for bad_str_len in [10_000u32, u32::MAX] {
        let mut bad = pos_valid.clone();
        let offsets_start = HEADER_LEN + 8 + 8;
        let payload_start = offsets_start + 8 * 4;
        // Column 6 is the Utf8 column; read its relative offset from the offset table.
        let col6_off = u32::from_le_bytes(
            bad[offsets_start + 6 * 4..offsets_start + 7 * 4]
                .try_into()
                .unwrap(),
        ) as usize;
        bad[payload_start + col6_off..payload_start + col6_off + 4]
            .copy_from_slice(&bad_str_len.to_le_bytes());
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::TruncatedPayload { column: 6, .. })
        ));
    }

    // 1i. Invalid UTF-8 bytes in a Utf8 column value.
    {
        let mut bad = pos_valid.clone();
        let offsets_start = HEADER_LEN + 8 + 8;
        let payload_start = offsets_start + 8 * 4;
        let col6_off = u32::from_le_bytes(
            bad[offsets_start + 6 * 4..offsets_start + 7 * 4]
                .try_into()
                .unwrap(),
        ) as usize;
        // Overwrite first two bytes of string data with invalid UTF-8 lead/continuation bytes.
        bad[payload_start + col6_off + 4] = 0xFF;
        bad[payload_start + col6_off + 5] = 0xFE;
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::InvalidUtf8 { column: 6, .. })
        ));
    }

    // 1j. Invalid UTF-8 in Named Mode column name.
    {
        let mut bad = named_valid.clone();
        let offsets_start = HEADER_LEN + 10 + 5; // meta(10) + tags(5)
        let payload_start = offsets_start + 5 * 4;
        // Column 0 is "user_id" at offset 0: 2-byte name_len followed by name bytes.
        bad[payload_start + 2] = 0xC0;
        bad[payload_start + 3] = 0xAF;
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::InvalidNameUtf8 { column: 0, .. })
        ));
    }

    // 1k. Truncated 8-byte fixed-width I64 (adjust total_len to match truncated buffer).
    {
        let mut bad = Vec::with_capacity(64);
        let mut b = RowTapeBuilder::positional_in_vec(&mut bad, 1, 1, &[]).unwrap();
        b.put_i64(42).unwrap();
        b.finish().unwrap();
        bad.pop(); // drop 1 byte of the 8-byte i64
        let new_len = bad.len() as u32;
        bad[12..16].copy_from_slice(&new_len.to_le_bytes());
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::TruncatedPayload { column: 0, needed: 8, remaining: 7 })
        ));
    }

    // ---- 2. Seeded PRNG randomized corruption & fuzzing ----
    const SEED: u64 = 0x524F_5754_4150_4501; // "ROWTAPE\x01"
    let mut rng = Rng::new(SEED);
    let templates = [&pos_valid, &pos_compact, &named_valid, &named_compact];

    #[derive(Default)]
    struct ClassStats {
        trials: usize,
        rejected: usize,
        accepted: usize,
    }
    impl ClassStats {
        fn record(&mut self, res: Result<(), TapeError>) {
            self.trials += 1;
            match res {
                Ok(()) => self.accepted += 1,
                Err(_) => self.rejected += 1,
            }
        }
        fn silent_accept_pct(&self) -> f64 {
            100.0 * (self.accepted as f64) / (self.trials as f64)
        }
    }

    let mut trunc_stats = ClassStats::default();
    let mut bitflip_stats = ClassStats::default();
    let mut random_stats = ClassStats::default();
    let mut header_valid_stats = ClassStats::default();

    // 2a. 4,000 random truncations (both raw and with header total_len patched to truncated size).
    for _ in 0..4_000 {
        let base = templates[rng.gen_range(templates.len())];
        let cut = rng.gen_range(base.len());
        let mut slice = base[..cut].to_vec();
        if rng.next_u64() & 1 == 0 && slice.len() >= HEADER_LEN {
            let new_len = slice.len() as u32;
            slice[12..16].copy_from_slice(&new_len.to_le_bytes());
        }
        trunc_stats.record(exercise_untrusted_no_panic(&slice));
    }

    // 2b. 6,000 random bit flips (1 to 4 flipped bits per trial) on valid frames.
    // Note: without a frame checksum, bit flips inside primitive payloads (i64/f64/ts),
    // opaque bytes, metadata, schema_id, or valid ASCII/UTF-8 bytes remain structurally valid
    // and are counted under silent acceptance rather than treated as parser bugs.
    for _ in 0..6_000 {
        let mut mutated = templates[rng.gen_range(templates.len())].clone();
        let flips = 1 + rng.gen_range(4);
        for _ in 0..flips {
            let byte_idx = rng.gen_range(mutated.len());
            let bit = 1u8 << rng.gen_range(8);
            mutated[byte_idx] ^= bit;
        }
        bitflip_stats.record(exercise_untrusted_no_panic(&mutated));
    }

    // 2c. 5,000 completely random byte buffers (lengths 0..=512).
    for _ in 0..5_000 {
        let len = rng.gen_range(513);
        let mut raw = vec![0u8; len];
        rng.fill_bytes(&mut raw);
        random_stats.record(exercise_untrusted_no_panic(&raw));
    }

    // 2d. 5,000 header-valid random-body frames (reaches deep tag/offset/UTF-8 decoding paths).
    for _ in 0..5_000 {
        let len = HEADER_LEN + rng.gen_range(256);
        let mut raw = vec![0u8; len];
        rng.fill_bytes(&mut raw);
        raw[0..2].copy_from_slice(&MAGIC_VERSION.to_le_bytes());
        let flags = match rng.gen_range(4) {
            0 => 0u16,
            1 => FLAG_HAS_OFFSET_TABLE,
            2 => FLAG_NAMED,
            _ => FLAG_NAMED | FLAG_HAS_OFFSET_TABLE,
        };
        raw[2..4].copy_from_slice(&flags.to_le_bytes());
        let col_count = (rng.gen_range(20)) as u16;
        let meta_len = (rng.gen_range(24)) as u16;
        raw[8..10].copy_from_slice(&col_count.to_le_bytes());
        raw[10..12].copy_from_slice(&meta_len.to_le_bytes());
        raw[12..16].copy_from_slice(&(len as u32).to_le_bytes());
        header_valid_stats.record(exercise_untrusted_no_panic(&raw));
    }

    let total_cases = trunc_stats.trials
        + bitflip_stats.trials
        + random_stats.trials
        + header_valid_stats.trials;
    let total_rejected = trunc_stats.rejected
        + bitflip_stats.rejected
        + random_stats.rejected
        + header_valid_stats.rejected;
    let total_accepted = trunc_stats.accepted
        + bitflip_stats.accepted
        + random_stats.accepted
        + header_valid_stats.accepted;

    // Every truncated frame must be rejected, and pure random bytes should reject at ~100%
    // (16-bit magic + exact 32-bit total_len makes accidental valid frames negligible).
    assert_eq!(
        trunc_stats.accepted, 0,
        "truncated frames must never validate cleanly"
    );
    assert_eq!(
        random_stats.accepted, 0,
        "completely random buffers should not pass magic + total_len + body validation"
    );

    println!("\n=== test_fuzz_and_corruption_safety ===");
    println!("PRNG seed: 0x{SEED:016x} | Total trials: {total_cases} | Panics: 0");
    println!(
        "  random_truncations:    rejected={}/{} | silent_accept={} ({:.2}%)",
        trunc_stats.rejected,
        trunc_stats.trials,
        trunc_stats.accepted,
        trunc_stats.silent_accept_pct()
    );
    println!(
        "  random_bit_flips:      rejected={}/{} | silent_accept={} ({:.2}%)",
        bitflip_stats.rejected,
        bitflip_stats.trials,
        bitflip_stats.accepted,
        bitflip_stats.silent_accept_pct()
    );
    println!(
        "  random_bytes:          rejected={}/{} | silent_accept={} ({:.2}%)",
        random_stats.rejected,
        random_stats.trials,
        random_stats.accepted,
        random_stats.silent_accept_pct()
    );
    println!(
        "  header_valid_random:   rejected={}/{} | silent_accept={} ({:.2}%)",
        header_valid_stats.rejected,
        header_valid_stats.trials,
        header_valid_stats.accepted,
        header_valid_stats.silent_accept_pct()
    );
    println!(
        "  TOTAL:                 rejected={}/{} | silent_accept={} ({:.2}%)",
        total_rejected,
        total_cases,
        total_accepted,
        100.0 * (total_accepted as f64) / (total_cases as f64)
    );
}
