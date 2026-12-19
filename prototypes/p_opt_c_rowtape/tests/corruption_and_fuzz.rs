//! Corruption safety, lazy-validation contract (M3), seeded PRNG fuzz tests with
//! silent-corruption breakdown (M4), `catch_unwind` positive control (M5),
//! non-canonical frame acceptance characterization (M7 / R1a), work amplification +
//! `validate_strict` benchmark (R1b/c), builder flag/poison safety (R2), and iterator
//! `size_hint` contract (R8).

use p_opt_c_rowtape::{
    FLAG_HAS_OFFSET_TABLE, FLAG_NAMED, HEADER_LEN, MAGIC_VERSION, RowTapeBuilder, RowTapeView,
    TapeError, TapeValue, TypeTag,
};
use std::hint::black_box;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;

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

fn header_h(flags: u16, columns: u16, total: u32) -> Vec<u8> {
    let mut h = Vec::with_capacity(HEADER_LEN);
    h.extend_from_slice(&[0x52, 0x01]); // MAGIC_VERSION (0x0152 LE)
    h.extend_from_slice(&flags.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes()); // schema_id = 0
    h.extend_from_slice(&columns.to_le_bytes());
    h.extend_from_slice(&0u16.to_le_bytes()); // meta_len = 0
    h.extend_from_slice(&total.to_le_bytes());
    h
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
        let _ = view.validate_strict();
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

fn decoded_columns_identical(orig: &[u8], mutated: &[u8]) -> bool {
    let Ok(ov) = RowTapeView::parse(orig) else {
        return false;
    };
    let Ok(mv) = RowTapeView::parse(mutated) else {
        return false;
    };
    if ov.col_count() != mv.col_count() || ov.is_named() != mv.is_named() {
        return false;
    }
    for i in 0..ov.col_count() {
        if ov.is_named() {
            let Ok((on, ov_val)) = ov.named_column(i) else {
                return false;
            };
            let Ok((mn, mv_val)) = mv.named_column(i) else {
                return false;
            };
            if on != mn || !ov_val.bit_eq(&mv_val) {
                return false;
            }
        } else {
            let Ok(ov_val) = ov.column(i) else {
                return false;
            };
            let Ok(mv_val) = mv.column(i) else {
                return false;
            };
            if !ov_val.bit_eq(&mv_val) {
                return false;
            }
        }
    }
    true
}

#[test]
fn test_fuzz_and_corruption_safety() {
    // M5: Positive control proving `catch_unwind` catches panics in this profile.
    let unwind_probe = catch_unwind(|| -> () {
        panic!("catch_unwind positive control");
    });
    assert!(
        unwind_probe.is_err(),
        "catch_unwind positive control failed: test profile must support unwinding"
    );

    let pos_valid = make_valid_positional(true);
    let pos_compact = make_valid_positional(false);
    let named_valid = make_valid_named(true);
    let named_compact = make_valid_named(false);

    // Sanity check: all four valid fixtures validate cleanly under both modes.
    assert!(exercise_untrusted_no_panic(&pos_valid).is_ok());
    assert!(exercise_untrusted_no_panic(&pos_compact).is_ok());
    assert!(exercise_untrusted_no_panic(&named_valid).is_ok());
    assert!(exercise_untrusted_no_panic(&named_compact).is_ok());
    assert!(RowTapeView::parse_strict(&pos_valid).is_ok());
    assert!(RowTapeView::parse_strict(&pos_compact).is_ok());
    assert!(RowTapeView::parse_strict(&named_valid).is_ok());
    assert!(RowTapeView::parse_strict(&named_compact).is_ok());

    // ---- 1. Hand-picked deterministic corruption cases ----

    // 1a. Truncated headers (0..16 bytes) -> rejected eagerly in parse().
    for len in 0..HEADER_LEN {
        assert!(matches!(
            RowTapeView::parse(&pos_valid[..len]),
            Err(TapeError::TruncatedHeader { actual_len }) if actual_len == len
        ));
    }

    // 1b. Invalid magic/version -> rejected eagerly in parse().
    {
        let mut bad = pos_valid.clone();
        bad[0] ^= 0xFF;
        assert!(matches!(
            RowTapeView::parse(&bad),
            Err(TapeError::InvalidMagic { .. })
        ));
    }

    // 1c. Reserved flag bits set -> rejected eagerly in parse().
    {
        let mut bad = pos_valid.clone();
        bad[2..4].copy_from_slice(&0x0004u16.to_le_bytes());
        assert!(matches!(
            RowTapeView::parse(&bad),
            Err(TapeError::InvalidFlags { flags: 0x0004 })
        ));
    }

    // 1d. Header total_len mismatch -> rejected eagerly in parse().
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

    // 1e. Section overflow -> rejected eagerly in parse().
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

    // M3: Cases 1f..1k explicitly verify the lazy validation contract.

    // 1f. Invalid type tag (8, 42, 255) on column 2.
    for bad_tag in [8u8, 42u8, 255u8] {
        let mut bad = pos_valid.clone();
        let tags_start = HEADER_LEN + 8;
        bad[tags_start + 2] = bad_tag;

        let view = RowTapeView::parse(&bad).expect("lazy parse succeeds on header-valid frame");
        assert!(matches!(
            view.column(2),
            Err(TapeError::InvalidTag { column: 2, tag }) if tag == bad_tag
        ));
        assert_eq!(view.column(0).unwrap(), TapeValue::I64(-123_456_789));
        assert_eq!(view.column(6).unwrap(), TapeValue::Utf8("hello-utf8-🦀-世界"));
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::InvalidTag { column: 2, tag }) if tag == bad_tag
        ));
    }

    // 1g. Out-of-bounds offset in offset table on column 0.
    for bad_off in [999_999u32, u32::MAX] {
        let mut bad = pos_valid.clone();
        let offsets_start = HEADER_LEN + 8 + 8;
        bad[offsets_start..offsets_start + 4].copy_from_slice(&bad_off.to_le_bytes());

        let view = RowTapeView::parse(&bad).expect("lazy parse succeeds on header-valid frame");
        assert!(matches!(
            view.column(0),
            Err(TapeError::OffsetOutOfBounds { column: 0, .. })
        ));
        assert_eq!(view.column(1).unwrap(), TapeValue::Bool(true));
        assert_eq!(view.column(6).unwrap(), TapeValue::Utf8("hello-utf8-🦀-世界"));
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::OffsetOutOfBounds { column: 0, .. })
        ));
    }

    // 1h. Out-of-bounds u32 string length prefix on column 6.
    for bad_str_len in [10_000u32, u32::MAX] {
        let mut bad = pos_valid.clone();
        let offsets_start = HEADER_LEN + 8 + 8;
        let payload_start = offsets_start + 8 * 4;
        let col6_off = u32::from_le_bytes(
            bad[offsets_start + 6 * 4..offsets_start + 7 * 4]
                .try_into()
                .unwrap(),
        ) as usize;
        bad[payload_start + col6_off..payload_start + col6_off + 4]
            .copy_from_slice(&bad_str_len.to_le_bytes());

        let view = RowTapeView::parse(&bad).expect("lazy parse succeeds on header-valid frame");
        assert!(matches!(
            view.column(6),
            Err(TapeError::TruncatedPayload { column: 6, .. })
        ));
        assert_eq!(view.column(0).unwrap(), TapeValue::I64(-123_456_789));
        assert_eq!(
            view.column(7).unwrap(),
            TapeValue::Bytes(&[0x01, 0x02, 0xff, 0xfe, 0x00])
        );
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::TruncatedPayload { column: 6, .. })
        ));
    }

    // 1i. Invalid UTF-8 bytes in a Utf8 column value (column 6).
    {
        let mut bad = pos_valid.clone();
        let offsets_start = HEADER_LEN + 8 + 8;
        let payload_start = offsets_start + 8 * 4;
        let col6_off = u32::from_le_bytes(
            bad[offsets_start + 6 * 4..offsets_start + 7 * 4]
                .try_into()
                .unwrap(),
        ) as usize;
        bad[payload_start + col6_off + 4] = 0xFF;
        bad[payload_start + col6_off + 5] = 0xFE;

        let view = RowTapeView::parse(&bad).expect("lazy parse succeeds on header-valid frame");
        assert!(matches!(
            view.column(6),
            Err(TapeError::InvalidUtf8 { column: 6, .. })
        ));
        assert_eq!(view.column(0).unwrap(), TapeValue::I64(-123_456_789));
        assert_eq!(
            view.column(7).unwrap(),
            TapeValue::Bytes(&[0x01, 0x02, 0xff, 0xfe, 0x00])
        );
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::InvalidUtf8 { column: 6, .. })
        ));
    }

    // 1j. Invalid UTF-8 in Named Mode column name (column 0).
    {
        let mut bad = named_valid.clone();
        let offsets_start = HEADER_LEN + 10 + 5;
        let payload_start = offsets_start + 5 * 4;
        bad[payload_start + 2] = 0xC0;
        bad[payload_start + 3] = 0xAF;

        let view = RowTapeView::parse(&bad).expect("lazy parse succeeds on header-valid frame");
        assert!(matches!(
            view.named_column(0),
            Err(TapeError::InvalidNameUtf8 { column: 0, .. })
        ));
        assert_eq!(
            view.named_column(3).unwrap(),
            ("email", TapeValue::Utf8("alice@example.org"))
        );
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::InvalidNameUtf8 { column: 0, .. })
        ));
    }

    // 1k. Truncated 8-byte fixed-width I64 (2-column row: col 0 intact, col 1 truncated).
    {
        let mut bad = Vec::with_capacity(64);
        let mut b = RowTapeBuilder::positional_in_vec(&mut bad, 1, 2, &[]).unwrap();
        b.put_bool(true).unwrap();
        b.put_i64(42).unwrap();
        b.finish().unwrap();
        bad.pop();
        let new_len = bad.len() as u32;
        bad[12..16].copy_from_slice(&new_len.to_le_bytes());

        let view = RowTapeView::parse(&bad).expect("lazy parse succeeds on header-valid frame");
        assert_eq!(view.column(0).unwrap(), TapeValue::Bool(true));
        assert!(matches!(
            view.column(1),
            Err(TapeError::TruncatedPayload {
                column: 1,
                needed: 8,
                remaining: 7
            })
        ));
        assert!(matches!(
            RowTapeView::parse_validated(&bad),
            Err(TapeError::TruncatedPayload {
                column: 1,
                needed: 8,
                remaining: 7
            })
        ));
    }

    // ---- 2. Seeded PRNG randomized corruption & fuzzing (M4) ----
    const SEED: u64 = 0x524F_5754_4150_4501;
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
    let mut bitflip_same_values: usize = 0;
    let mut bitflip_diff_values: usize = 0;
    let mut random_stats = ClassStats::default();
    let mut header_valid_stats = ClassStats::default();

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

    for _ in 0..6_000 {
        let orig = templates[rng.gen_range(templates.len())];
        let mut mutated = orig.clone();
        let flips = 1 + rng.gen_range(4);
        for _ in 0..flips {
            let byte_idx = rng.gen_range(mutated.len());
            let bit = 1u8 << rng.gen_range(8);
            mutated[byte_idx] ^= bit;
        }
        let res = exercise_untrusted_no_panic(&mutated);
        if res.is_ok() {
            if decoded_columns_identical(orig, &mutated) {
                bitflip_same_values += 1;
            } else {
                bitflip_diff_values += 1;
            }
        }
        bitflip_stats.record(res);
    }

    for _ in 0..5_000 {
        let len = rng.gen_range(513);
        let mut raw = vec![0u8; len];
        rng.fill_bytes(&mut raw);
        random_stats.record(exercise_untrusted_no_panic(&raw));
    }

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

    assert_eq!(bitflip_same_values + bitflip_diff_values, bitflip_stats.accepted);
    assert_eq!(trunc_stats.accepted, 0, "truncated frames must never validate cleanly");
    assert_eq!(random_stats.accepted, 0, "completely random buffers should not validate cleanly");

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
        "  random_bit_flips:      rejected={}/{} | silent_accept={} ({:.2}%) [same_values={} ({:.2}%), diff_values/silent_corruption={} ({:.2}%)]",
        bitflip_stats.rejected,
        bitflip_stats.trials,
        bitflip_stats.accepted,
        bitflip_stats.silent_accept_pct(),
        bitflip_same_values,
        100.0 * (bitflip_same_values as f64) / (bitflip_stats.trials as f64),
        bitflip_diff_values,
        100.0 * (bitflip_diff_values as f64) / (bitflip_stats.trials as f64),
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

/// M7 & R1(a): Byte-exact constructions of all five Codex non-canonical frames, proving
/// `parse_validated` accepts them (memory safety only) and `parse_strict` rejects every one.
#[test]
fn test_non_canonical_accepted_frames() {
    // 1. Shared payload: H(2,2,34) || 03 03 || LE32(0) || LE32(0) || LE64(42)
    let mut shared = header_h(2, 2, 34);
    shared.extend_from_slice(&[0x03, 0x03]);
    shared.extend_from_slice(&0u32.to_le_bytes());
    shared.extend_from_slice(&0u32.to_le_bytes());
    shared.extend_from_slice(&42i64.to_le_bytes());
    assert_eq!(shared.len(), 34);
    let v_shared = RowTapeView::parse_validated(&shared).expect("shared payload accepted by validate_all");
    assert_eq!(v_shared.column(0).unwrap(), TapeValue::I64(42));
    assert_eq!(v_shared.column(1).unwrap(), TapeValue::I64(42));
    assert!(matches!(
        RowTapeView::parse_strict(&shared),
        Err(TapeError::NonCanonicalOffset {
            column: 1,
            expected_offset: 8,
            actual_offset: 0
        })
    ));

    // 2. Partial overlap: H(2,2,38) || 03 03 || LE32(0) || LE32(4) || twelve zero bytes
    let mut partial = header_h(2, 2, 38);
    partial.extend_from_slice(&[0x03, 0x03]);
    partial.extend_from_slice(&0u32.to_le_bytes());
    partial.extend_from_slice(&4u32.to_le_bytes());
    partial.extend_from_slice(&[0u8; 12]);
    assert_eq!(partial.len(), 38);
    let v_partial = RowTapeView::parse_validated(&partial).expect("partial overlap accepted by validate_all");
    assert_eq!(v_partial.column(0).unwrap(), TapeValue::I64(0));
    assert_eq!(v_partial.column(1).unwrap(), TapeValue::I64(0));
    assert!(matches!(
        RowTapeView::parse_strict(&partial),
        Err(TapeError::NonCanonicalOffset {
            column: 1,
            expected_offset: 8,
            actual_offset: 4
        })
    ));

    // 3. Decreasing offsets: H(2,2,42) || 03 03 || LE32(8) || LE32(0) || LE64(11) || LE64(22)
    let mut decreasing = header_h(2, 2, 42);
    decreasing.extend_from_slice(&[0x03, 0x03]);
    decreasing.extend_from_slice(&8u32.to_le_bytes());
    decreasing.extend_from_slice(&0u32.to_le_bytes());
    decreasing.extend_from_slice(&11i64.to_le_bytes());
    decreasing.extend_from_slice(&22i64.to_le_bytes());
    assert_eq!(decreasing.len(), 42);
    let v_dec = RowTapeView::parse_validated(&decreasing).expect("decreasing offsets accepted by validate_all");
    assert_eq!(v_dec.column(0).unwrap(), TapeValue::I64(22));
    assert_eq!(v_dec.column(1).unwrap(), TapeValue::I64(11));
    assert!(matches!(
        RowTapeView::parse_strict(&decreasing),
        Err(TapeError::NonCanonicalOffset {
            column: 0,
            expected_offset: 0,
            actual_offset: 8
        })
    ));

    // 4. Unused prefix: H(2,1,37) || 03 || LE32(8) || LE64(11) || LE64(22)
    let mut unused_prefix = header_h(2, 1, 37);
    unused_prefix.push(0x03);
    unused_prefix.extend_from_slice(&8u32.to_le_bytes());
    unused_prefix.extend_from_slice(&11i64.to_le_bytes());
    unused_prefix.extend_from_slice(&22i64.to_le_bytes());
    assert_eq!(unused_prefix.len(), 37);
    let v_pre = RowTapeView::parse_validated(&unused_prefix).expect("unused prefix accepted by validate_all");
    assert_eq!(v_pre.column(0).unwrap(), TapeValue::I64(22));
    assert!(matches!(
        RowTapeView::parse_strict(&unused_prefix),
        Err(TapeError::NonCanonicalOffset {
            column: 0,
            expected_offset: 0,
            actual_offset: 8
        })
    ));

    // 5. Trailing payload: H(0,0,17) || ff
    let mut trailing = header_h(0, 0, 17);
    trailing.push(0xff);
    assert_eq!(trailing.len(), 17);
    let v_trail = RowTapeView::parse_validated(&trailing).expect("trailing payload accepted by validate_all");
    assert_eq!(v_trail.col_count(), 0);
    assert!(matches!(
        RowTapeView::parse_strict(&trailing),
        Err(TapeError::TrailingPayload {
            consumed: 0,
            payload_len: 1
        })
    ));
}

/// R1(b) & R1(c): Measures aliased-offset UTF-8 work amplification under `validate_all`
/// vs O(frame) immediate rejection under `validate_strict`, plus strict vs non-strict
/// cost on 100,000 canonical 10-column rows.
#[test]
fn test_r1_work_amplification_and_validate_strict() {
    fn build_aliased_utf8_frame(cols: u16, str_len: usize) -> Vec<u8> {
        let total = HEADER_LEN + usize::from(cols) + usize::from(cols) * 4 + 4 + str_len;
        let mut buf = header_h(FLAG_HAS_OFFSET_TABLE, cols, total as u32);
        buf.resize(HEADER_LEN + usize::from(cols), TypeTag::Utf8 as u8);
        buf.resize(HEADER_LEN + usize::from(cols) + usize::from(cols) * 4, 0u8); // all offsets = 0
        buf.extend_from_slice(&(str_len as u32).to_le_bytes());
        buf.resize(total, b'a');
        buf
    }

    println!("\n=== test_r1_work_amplification_and_validate_strict ===");

    for cols in [4_096u16, 65_535u16] {
        const STR_LEN: usize = 65_536;
        let frame = build_aliased_utf8_frame(cols, STR_LEN);
        let logical_bytes = (cols as u64) * (STR_LEN as u64);
        let amp_factor = logical_bytes as f64 / frame.len() as f64;

        let view = RowTapeView::parse(&frame).unwrap();

        let t0 = Instant::now();
        view.validate_all()
            .expect("non-strict validate_all accepts aliased UTF-8 frame");
        let non_strict_ms = t0.elapsed().as_secs_f64() * 1_000.0;

        let t1 = Instant::now();
        let strict_err = view
            .validate_strict()
            .expect_err("validate_strict must reject aliased offsets immediately");
        let strict_us = t1.elapsed().as_secs_f64() * 1_000_000.0;

        assert!(matches!(
            strict_err,
            TapeError::NonCanonicalOffset {
                column: 1,
                expected_offset: 65_540,
                actual_offset: 0
            }
        ));

        println!(
            "Aliased UTF-8 ({cols} cols -> 1x 64 KiB str): frame={} B, validate_all scanned={} B ({:.0}x amp) in {:.2} ms | validate_strict rejected in {:.2} us",
            frame.len(),
            logical_bytes,
            amp_factor,
            non_strict_ms,
            strict_us
        );
    }

    // Compare validate_all vs validate_strict cost on 100,000 canonical 10-column varied rows.
    const ROWS: usize = 100_000;
    const RUNS: usize = 5;
    let pool = [
        "hello-ascii-worker-001",
        "日本語テキスト🚀🔥",
        "café naïve résumé — über",
        "col7-target-payload-αβγδ-1234567890",
    ];
    let mut arena = Vec::with_capacity(ROWS * 240);
    let mut ranges = Vec::with_capacity(ROWS);
    let mut scratch = Vec::with_capacity(512);
    for i in 0..ROWS {
        let mut b =
            RowTapeBuilder::positional_in_vec(&mut scratch, 42, 10, b"tenant=acme;v=1!").unwrap();
        b.put_i64(i as i64).unwrap();
        b.put_bool(i % 2 == 0).unwrap();
        b.put_f64((i as f64) * 0.25).unwrap();
        b.put_timestamp_us(1_700_000_000_000_000 + i as i64).unwrap();
        b.put_str(pool[i % pool.len()]).unwrap();
        b.put_bytes(&[0xde, 0xad, 0xbe, 0xef]).unwrap();
        b.put_null().unwrap();
        b.put_str(pool[(i + 1) % pool.len()]).unwrap();
        b.put_i64(-(i as i64)).unwrap();
        b.put_bytes(&[1, 2, 3]).unwrap();
        let len = b.finish().unwrap();
        let start = arena.len();
        arena.extend_from_slice(&scratch[..len]);
        ranges.push((start, start + len));
    }

    let mut non_strict_ns = Vec::with_capacity(RUNS);
    let mut strict_ns = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let t0 = Instant::now();
        let mut ok_count = 0usize;
        for &(s, e) in &ranges {
            let v = RowTapeView::parse_validated(black_box(&arena[s..e])).unwrap();
            ok_count += black_box(v.col_count());
        }
        black_box(ok_count);
        non_strict_ns.push(t0.elapsed().as_nanos() as f64 / ROWS as f64);

        let t1 = Instant::now();
        let mut ok_count_s = 0usize;
        for &(s, e) in &ranges {
            let v = RowTapeView::parse_strict(black_box(&arena[s..e])).unwrap();
            ok_count_s += black_box(v.col_count());
        }
        black_box(ok_count_s);
        strict_ns.push(t1.elapsed().as_nanos() as f64 / ROWS as f64);
    }
    non_strict_ns.sort_by(f64::total_cmp);
    strict_ns.sort_by(f64::total_cmp);

    println!(
        "Canonical 10-col rows (5 runs x 100k): parse_validated min={:.2}, median={:.2}, max={:.2} ns/row | parse_strict min={:.2}, median={:.2}, max={:.2} ns/row",
        non_strict_ns[0],
        non_strict_ns[RUNS / 2],
        non_strict_ns[RUNS - 1],
        strict_ns[0],
        strict_ns[RUNS / 2],
        strict_ns[RUNS - 1]
    );
}

/// R2: Verifies builder rejects reserved flags in `begin` and poisons itself on first failed write.
#[test]
fn test_r2_builder_flags_and_poisoning() {
    // 1. Reserved flag bit 0x0004 rejected at begin().
    let mut buf = Vec::with_capacity(64);
    assert!(matches!(
        RowTapeBuilder::begin(&mut buf, 0, 0, &[], 0x0004),
        Err(TapeError::InvalidFlags { flags: 0x0004 })
    ));

    // 2. 21-byte slice: fits header(16) + tag(1) + offset(4) = 21, fails on put_i64(1),
    // then finish_slice() must fail with BuilderPoisoned instead of finalizing a truncated frame.
    let mut slice = [0u8; 21];
    let mut sb = RowTapeBuilder::positional_in_slice(&mut slice, 0, 1, &[]).unwrap();
    assert!(matches!(
        sb.put_i64(1),
        Err(TapeError::BufferTooSmall { .. })
    ));
    assert!(matches!(
        sb.finish_slice(),
        Err(TapeError::BuilderPoisoned)
    ));

    // 3. 2-column Named Mode: oversized name (65536 bytes) fails with LengthOverflow,
    // poisoning the builder so the next put_named_i64 and finish both return BuilderPoisoned.
    let oversized_name = "a".repeat(65_536);
    let mut nb = RowTapeBuilder::named_in_vec(&mut buf, 0, 2, &[]).unwrap();
    assert!(matches!(
        nb.put_named_i64(&oversized_name, 1),
        Err(TapeError::LengthOverflow {
            field: "name_len",
            len: 65_536
        })
    ));
    assert!(matches!(
        nb.put_named_i64("k", 2),
        Err(TapeError::BuilderPoisoned)
    ));
    assert!(matches!(nb.finish(), Err(TapeError::BuilderPoisoned)));
}

/// R8: Verifies both `RowTapeIter` and `RowTapeNamedIter` honor `size_hint` bounds even on error.
#[test]
fn test_r8_iterator_size_hint_after_error() {
    // Positional 2-col frame with invalid tag at col 0.
    let mut pos = Vec::with_capacity(64);
    let mut b = RowTapeBuilder::positional_in_vec(&mut pos, 1, 2, &[]).unwrap();
    b.put_i64(10).unwrap();
    b.put_i64(20).unwrap();
    b.finish().unwrap();
    pos[HEADER_LEN] = 0xFF; // corrupt col 0 tag

    let view = RowTapeView::parse(&pos).unwrap();
    let mut it = view.iter();
    assert_eq!(it.size_hint(), (0, Some(2)));
    assert!(matches!(
        it.next(),
        Some(Err(TapeError::InvalidTag { column: 0, tag: 0xFF }))
    ));
    assert_eq!(it.size_hint(), (0, Some(0)));
    assert!(it.next().is_none());

    // Positional 2-col frame with valid col 0 and invalid tag at col 1.
    let mut pos2 = Vec::with_capacity(64);
    let mut b2 = RowTapeBuilder::positional_in_vec(&mut pos2, 1, 2, &[]).unwrap();
    b2.put_i64(10).unwrap();
    b2.put_i64(20).unwrap();
    b2.finish().unwrap();
    pos2[HEADER_LEN + 1] = 0xEE; // corrupt col 1 tag

    let view2 = RowTapeView::parse(&pos2).unwrap();
    let mut it2 = view2.iter();
    assert_eq!(it2.size_hint(), (0, Some(2)));
    assert_eq!(it2.next().unwrap().unwrap(), TapeValue::I64(10));
    assert_eq!(it2.size_hint(), (0, Some(1)));
    assert!(matches!(
        it2.next(),
        Some(Err(TapeError::InvalidTag { column: 1, tag: 0xEE }))
    ));
    assert_eq!(it2.size_hint(), (0, Some(0)));
    assert!(it2.next().is_none());

    // Named 2-col frame with invalid tag at col 0.
    let mut named = Vec::with_capacity(64);
    let mut nb = RowTapeBuilder::named_in_vec(&mut named, 0, 2, &[]).unwrap();
    nb.put_named_i64("a", 1).unwrap();
    nb.put_named_i64("b", 2).unwrap();
    nb.finish().unwrap();
    named[HEADER_LEN] = 0xFE;

    let nview = RowTapeView::parse(&named).unwrap();
    let mut nit = nview.iter_named().unwrap();
    assert_eq!(nit.size_hint(), (0, Some(2)));
    assert!(matches!(
        nit.next(),
        Some(Err(TapeError::InvalidTag { column: 0, tag: 0xFE }))
    ));
    assert_eq!(nit.size_hint(), (0, Some(0)));
    assert!(nit.next().is_none());
}
