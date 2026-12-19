# RowTape v1 Wire Format Specification

`RowTape` is a little-endian, unaligned-safe, single-row binary wire format designed for zero-allocation single-pass construction across polyglot FFI boundaries (Python/PyO3, Node/napi-rs, Rust) and O(1) zero-copy random column access into columnar sinks such as DuckDB.

## Frame Layout

Every frame is a contiguous byte slice `[0..total_len)` with five sequential sections:

```text
+---------------------------------------------------------------+
| Fixed Header (16 bytes, little-endian)                        |
+---------------------------------------------------------------+
| Metadata Slice (meta_len bytes)                               |
+---------------------------------------------------------------+
| Type & Null Tag Array (col_count bytes, 1 byte per column)    |
+---------------------------------------------------------------+
| Optional Column Offset Table (col_count * 4 bytes, LE u32)    |
|   (present iff flags & FLAG_HAS_OFFSET_TABLE != 0)            |
+---------------------------------------------------------------+
| Packed Value Tape (remaining bytes up to total_len)           |
+---------------------------------------------------------------+
```

No alignment padding is inserted between sections or between values. All multi-byte integers and floats are encoded in little-endian byte order and decoded via unaligned-safe byte-slice reads (`from_le_bytes`), requiring zero `unsafe` code.

## 1. Fixed Header (16 bytes)

| Byte Offset | Size | Field           | Type  | Description |
|-------------|------|-----------------|-------|-------------|
| `0..2`      | 2    | `magic_version` | `u16` | Constant `0x0152` (wire bytes `[0x52, 0x01]`, ASCII `'R'` + version `1`). |
| `2..4`      | 2    | `flags`         | `u16` | Bitfield of frame flags (see below). Reserved bits must be `0`. |
| `4..8`      | 4    | `schema_id`     | `u32` | Schema identifier in `SchemaDictionary` (Positional Mode) or optional schema hint (Named Mode, `0` if unused). |
| `8..10`     | 2    | `col_count`     | `u16` | Number of columns in the row (`0..=65535`). |
| `10..12`    | 2    | `meta_len`      | `u16` | Byte length of the Metadata Slice (`0..=65535`). |
| `12..16`    | 4    | `total_len`     | `u32` | Total byte length of the frame including the 16-byte header. Must equal the input slice length. |

### Flags (`u16`)

| Bit | Mask     | Name                    | Meaning |
|-----|----------|-------------------------|---------|
| 0   | `0x0001` | `FLAG_NAMED`            | `0` = Positional Mode; `1` = Named Mode (inline UTF-8 field names). |
| 1   | `0x0002` | `FLAG_HAS_OFFSET_TABLE` | `1` = `u32` offset table present for O(1) random column access; `0` = compact sequential mode without offset table. |
| 2..15 | `0xFFFC` | Reserved              | Must be `0`. Frames with any reserved bit set are rejected. |

## 2. Metadata Slice (`meta_len` bytes)

Occupies `[16 .. 16 + meta_len)`. Carries opaque transport or routing metadata (for example: table hint, tenant key, or trace context). Accessible in O(1) via `RowTapeView::meta()`.

## 3. Type & Null Tag Array (`col_count` bytes)

Occupies `[tags_start .. tags_start + col_count)` where `tags_start = 16 + meta_len`. Each byte `tags[k]` encodes the logical type and null/boolean state of column `k`:

| Tag Value | Variant       | Value Payload Bytes | Encoding |
|-----------|---------------|---------------------|----------|
| `0`       | `Null`        | `0`                 | None (no payload bytes written). |
| `1`       | `BoolTrue`    | `0`                 | None (boolean `true` encoded in tag). |
| `2`       | `BoolFalse`   | `0`                 | None (boolean `false` encoded in tag). |
| `3`       | `I64`         | `8`                 | Signed 64-bit two's complement integer, little-endian. |
| `4`       | `F64`         | `8`                 | IEEE-754 binary64 bits (`f64::to_bits`), little-endian. |
| `5`       | `TimestampUs` | `8`                 | Signed 64-bit microseconds since Unix epoch (`1970-01-01T00:00:00Z`), little-endian. |
| `6`       | `Utf8`        | `4 + len`           | `len: u32` (LE) followed by `len` valid UTF-8 bytes. |
| `7`       | `Bytes`       | `4 + len`           | `len: u32` (LE) followed by `len` opaque bytes. |
| `8..=255` | Reserved      | —                   | Invalid; rejected with `TapeError::InvalidTag`. |

## 4. Optional Column Offset Table

Present if and only if `flags & FLAG_HAS_OFFSET_TABLE != 0`.

Occupies `[offsets_start .. offsets_start + col_count * 4)` where `offsets_start = tags_start + col_count`.

Entry `k` (`offsets[k*4 .. k*4 + 4]`) is a little-endian `u32` byte offset relative to `payload_start` (`offsets_end`), pointing to the start of column `k`'s entry in the Packed Value Tape.

- In Positional Mode, `Null`, `BoolTrue`, and `BoolFalse` write 0 value bytes; their offset entry records the payload cursor at the time of writing (guaranteed `<= payload.len()`).
- In Named Mode, every column entry starts with its inline field name at `payload_start + offset[k]`, followed immediately by its value bytes (`0` bytes for `Null`/`BoolTrue`/`BoolFalse`).

## 5. Packed Value Tape

Occupies `[payload_start .. total_len)`.

### Positional Mode (`FLAG_NAMED == 0`)

Each column `k` stores only its value payload as defined in the Tag Array table above. Columns with tag `Null`, `BoolTrue`, or `BoolFalse` consume **0 payload bytes**.

### Named Mode (`FLAG_NAMED == 1`)

Each column `k` stores:

```text
[name_len: u16 LE][name_utf8: name_len bytes][value_payload]
```

- `name_utf8` must be valid UTF-8.
- `value_payload` follows the Tag Array table above (`0` bytes for `Null`, `BoolTrue`, `BoolFalse`).

## 6. Schema Dictionary (Positional Mode Companion)

In Positional Mode, `schema_id` references an entry in an out-of-band `SchemaDictionary` mapping `schema_id: u32` to ordered column definitions (names and expected types). This avoids repeating column names on every row while Named Mode handles ad-hoc/schemaless rows or schema-discovery handshakes.

## 7. Validation Semantics

- `RowTapeView::parse(&[u8])` performs **O(1) structural validation**: checks the 16-byte header, `magic_version`, reserved `flags`, exact `total_len == input.len()`, and overflow-checked section bounds (`meta`, `tags`, optional `offsets`, `payload`). It does **not** scan column tags, offsets, or payload bytes.
- `RowTapeView::column(k)` (and `named_column(k)`) performs **lazy O(1) per-column validation** when `FLAG_HAS_OFFSET_TABLE` is set: checks `k < col_count`, tag validity, offset bounds, value length bounds, and UTF-8 validity for column `k` alone without touching columns `0..k-1`.
- `RowTapeView::validate_all()` (or `RowTapeView::parse_validated(&[u8])`) performs **eager memory-safety validation** across every column's tag, bounds, and UTF-8 bytes without enforcing canonical packing (aliased, overlapping, non-monotonic, or trailing payload bytes are accepted).
- `RowTapeView::validate_strict()` (or `RowTapeView::parse_strict(&[u8])`) performs **single-pass canonical validation** in O(frame length) time: every column entry must start at the exact cursor where the previous entry ended (no aliasing, overlap, decreasing offsets, or gaps) and the final entry must end at `payload.len()` (no trailing unreferenced bytes), preventing aliased-offset UTF-8 work amplification.
- Malformed or adversarial byte sequences never panic and never invoke `unsafe` code; all errors are returned as structured `TapeError` values.

