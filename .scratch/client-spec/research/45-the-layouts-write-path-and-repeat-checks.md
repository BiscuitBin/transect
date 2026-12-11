# Research: the layout's write path and repeat checks, measured

- **Ticket:** `issues/45-decide-the-file-layouts-types-and-constraints.md`. Ticket 45 decides, and was to cite only the files already here. During its dialogs the maintainer asked for this run: "I want you to spin up an `agy` remote agent to test / verify your claims and perform some rough timing tests / comparisons on the writer side" (the declared json type), and "perform some quick research / tests to sanity check this idea and it's claims. As well as check pior-art" (comparing a repeat's bytes, with a bounded set of recent hashes).
- **Who ran it:** one remote Antigravity session (Gemini 4 Neon, xhigh), briefed and directed by Claude Opus 5.5, on 2026-12-11 UTC (2026-12-10, US Pacific). The text below is that session's report, restyled; its fit verdicts are its own.
- **Code:** throwaway, in `~/spike45` on the remote machine, outside the repository, and never committed. It is not a design. Its archives are kept with the session's scratch notes, not here: the first (`45-spike-src.tar.gz`, SHA-256 `0d25b2be45922ff7011a3432cb9a54da998612bb9f0636870a1d08611529a22b`), and a second made after the first review, with the addendum's scripts and raw logs (`45-spike-src2.tar.gz`, SHA-256 `8b8956c0865408c2f8da069f597caae54a6d8f8546be592c7c7a8793d78681b1`). The remote checkout of this repository, at `8cac79020eb2118c35e34eb52bc1c85e6da8bc0a`, was only read.
- **Web research:** read-only, authorised by the maintainer for this ticket's prior-art check.
- **State of this file:** the run's findings, corrected after the first review (Astra and Neon). Section 8 is the run's addendum: the code and raw output for what the first archive did not hold, and three corrections.

## 1. Machine and Toolchain

- **OS / Kernel:** Linux `devbox` 6.18.65 `#1-DevBox SMP PREEMPT_DYNAMIC` `x86_64` (Ubuntu 24.04)
- **Hypervisor / CPU:** KVM virtual machine, 2 vCPUs (`Intel(R) Xeon(R) CPU @ 2.30GHz`, 1 socket × 2 cores × 1 thread/core, AVX2/FMA/AES)
- **Memory:** 7.8 GiB RAM (8.0 GiB swap)
- **Filesystem:** overlay on `/` and `/tmp` and `/home/antigravity` (98G total, 85G available)
- **Rust:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`
- **C/C++ compiler:** `gcc` / `g++` `13.3.0` (Ubuntu 13.3.0-6ubuntu2~24.04.1), `cmake 3.28.3`
- **Python:** `Python 3.12.16`, `uv` at `/opt/pipx/bin/uv` (venv created in `~/spike45/.venv` with `duckdb==2.0.1`)

> Note: Timings are rough measurements from this 2-vCPU KVM Linux VM, not the maintainer's Mac.

## 2. Builds (B0, B1, B2)

All builds mirror research 34: Rust crate `duckdb = "=1.20001.0"` (bundled DuckDB `v2.0.1`), `default-features = false`, features `bundled` and `appender-arrow`, with `arrow = "=60.2.0"` (the `^60` version resolved by `duckdb 1.20001.0`). Release profile (`--release --offline`) with a separate `CARGO_TARGET_DIR` per build (`target-b0`, `target-b1`, `target-b2`) so each build measures a clean compile from scratch of `libduckdb-sys` and its Rust dependencies.

- **B0** (default features): `duckdb` with `bundled, appender-arrow` (C++ unity build: 281 core + 24 `core_functions` = 305 `.o` units).
- **B1** (`--features b1`): B0 + `duckdb/json` (305 + 11 `json` = 316 `.o` units).
- **B2** (`--features b2`): B0 + `duckdb/parquet` (305 + 65 `parquet` = 370 `.o` units).
- **Check-only add-on binaries (no DuckDB rebuild):** `c4_variant` (`--features c4_variant`, built in `target-b0`) adds `parquet-variant = "=60.2.0"`, `parquet-variant-compute = "=60.2.0"`, `parquet-variant-json = "=60.2.0"`; `c5_parquet` (`--features c5_parquet`, built in `target-b2`) adds those plus `parquet = "=60.2.0"` with `["arrow", "arrow_canonical_extension_types", "variant_experimental"]`.
- **Offline extension isolation:** Every Rust database opens with `Config::default().enable_autoload_extension(false)?.with("extension_directory", ext_dir)?`, where `ext_dir` is an empty temporary directory (`/tmp/spike45_out/ext_empty`), and asserts `SELECT current_setting('autoinstall_known_extensions')` and `SELECT current_setting('autoload_known_extensions')` are both `false` (`enable_autoload_extension(false)` sets both `autoinstall_known_extensions=0` and `autoload_known_extensions=0` in `duckdb-rs 1.20001.0` `src/config.rs`). Every Python readback connects with `config={"autoinstall_known_extensions": False, "autoload_known_extensions": False}`. Note that the PyPI `duckdb==2.0.1` wheel statically links `core_functions`, `icu`, `json`, and `parquet` (`loaded=True, installed=True` even with autoload/autoinstall off).

### Build Times and Sizes (`build_probe` release binary + `libduckdb.a`)

| Build | Features | C++ `.o` units | Clean build wall time | `libduckdb-sys` C++ build | `build_probe` unstripped | `build_probe` stripped | `libduckdb.a` | `liblibduckdb_sys.rlib` |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **B0** | `bundled, appender-arrow` | 305 | **2138.2 s** (35m 38s)* | 1930.7 s (32m 11s) | 76,323,752 B (72.79 MiB) | 61,140,616 B (58.31 MiB) | 153,976,854 B (146.84 MiB) | 154,754,950 B (147.59 MiB) |
| **B1** | B0 + `json` | 316 | **2141.4 s** (35m 41s) | 1940.8 s (32m 21s) | 77,488,664 B (73.90 MiB) | 62,121,992 B (59.24 MiB) | 157,060,574 B (149.78 MiB) | 157,838,672 B (150.53 MiB) |
| **B2** | B0 + `parquet` | 370 | **2295.4 s** (38m 15s) | 2087.8 s (34m 48s) | 80,126,168 B (76.41 MiB) | 64,213,192 B (61.24 MiB) | 164,403,532 B (156.79 MiB) | 165,181,628 B (157.53 MiB) |

*\*B0 build note: The initial `cargo build --release --offline --bin build_probe` ran 2127.32 s through `liblibduckdb_sys.rlib` (`1796963052.32` → `1796965179.64`), then hit `SIGPIPE` when its parent shell wrapper timed out at 10 minutes; a follow-up invocation compiled `duckdb` + `build_probe` and linked in 10.90 s (total 2138.22 s). `build_probe` verified: `version=v2.0.1 autoinstall=false autoload=false count=1`.* The first archive held no metrics file for B0; the addendum rebuilt one from the build's records (section 8).

## 3. Checks (C1 to C11)

Unless noted otherwise, all writes use `Appender::append_record_batch` with `autoinstall_known_extensions=false`, `autoload_known_extensions=false`, and an empty `extension_directory`.

### C1 — B0: Arrow `Utf8` JSON text appended into `VARIANT` column
- **Verdict:** **Confirmed.**
- **Code path:** `src/bin/checks.rs` (`check_c1`) creates `CREATE TABLE t (id BIGINT, v VARIANT)`, builds an Arrow `RecordBatch` with `Field::new("v", DataType::Utf8, true)` holding `{"a":1}` and `{"a":2,"nested":[10,20]}`, appends via `conn.appender("t")?.append_record_batch(batch)`, queries `typeof(v)`, `variant_typeof(v)`, `v::VARCHAR`, `v.a`, and `variant_extract(v, 'a')`, checkpoints, and reads back in Python `duckdb 2.0.1` (`verify_py.py::check_c1`) with `v::JSON::VARCHAR` and `to_json(v)::VARCHAR`.
- **Decisive output (Rust B0 + Python 2.0.1):**
  ```text
  row id=1 typeof=VARIANT variant_typeof=VARCHAR v::VARCHAR=Some("{\"a\":1}")
  row id=2 typeof=VARIANT variant_typeof=VARCHAR v::VARCHAR=Some("{\"a\":2,\"nested\":[10,20]}")
  extraction v.a on row 1: Ok((None, Some("VARIANT_NULL")))
  variant_extract(v, 'a') on row 1: Ok((None, Some("VARIANT_NULL")))
  Python readback:
    (1, 'VARIANT', 'VARCHAR', '{"a":1}', '"{\\"a\\":1}"', '"{\\"a\\":1}"')
    v.a: [(1, None, 'VARIANT_NULL'), (2, None, 'VARIANT_NULL')]
  ```
- **Takeaway:** Appending Arrow `Utf8` holding JSON text directly into a `VARIANT` column stores a `VARIANT` **string** (`variant_typeof = VARCHAR`), not a `VARIANT` object. Field extraction `v.a` returns `VARIANT_NULL`, and rendering as JSON (`v::JSON`) double-encodes it as a JSON string (`"{\"a\":1}"`).

### C2 — B0 vs B1: `JSON` column type & `::JSON` cast offline vs online
- **Verdict:** **Confirmed.**
- **Code path:** `src/bin/checks.rs` (`check_c2`) opens an in-memory DB with fresh empty `extension_directory` (`/tmp/spike45_out/ext_c2_offline` or `ext_c2_online`), executes `CREATE TABLE t (x JSON)` and `SELECT '{"a":1}'::JSON::VARCHAR`, and inspects `duckdb_extensions()`. Whenever `CREATE TABLE` succeeds, also runs bonus Q1.11 check appending malformed JSON `"{not valid json"` via `Appender::append_record_batch` vs SQL `INSERT`.
- **Decisive output (B0 offline):**
  ```text
  settings: autoinstall=false autoload=false extension_directory=/tmp/spike45_out/ext_c2_offline
  CREATE TABLE t (x JSON): Err(... "Catalog Error: Type with name \"JSON\" is not in the catalog, but it exists in the json extension. ...")
  SELECT '{"a":1}'::JSON::VARCHAR: Err(... "Catalog Error: Type with name \"JSON\" is not in the catalog, but it exists in the json extension. ...")
  duckdb_extensions[json]: name=json loaded=false installed=false install_path=""
  ```
- **Decisive output (B0 online, auto-load + auto-install ON):**
  ```text
  settings: autoinstall=true autoload=true extension_directory=/tmp/spike45_out/ext_c2_online
  CREATE TABLE t (x JSON): Ok(())
  SELECT '{"a":1}'::JSON::VARCHAR: Ok("{\"a\":1}")
  duckdb_extensions[json]: name=json loaded=true installed=true install_path="/tmp/spike45_out/ext_c2_online/v2.0.1/linux_amd64/json.duckdb_extension"
  ```
- **Decisive output (B1 offline, `duckdb/json` feature compiled in):**
  ```text
  settings: autoinstall=false autoload=false extension_directory=/tmp/spike45_out/ext_c2_offline
  CREATE TABLE t (x JSON): Ok(())
  SELECT '{"a":1}'::JSON::VARCHAR: Ok("{\"a\":1}")
  duckdb_extensions[json]: name=json loaded=true installed=true install_path="(BUILT-IN)"
  [Q1.11 bonus] Appender::append_record_batch malformed JSON into JSON col: Ok(())
  [Q1.11 bonus] stored raw value in JSON col: Ok("{not valid json")
  [Q1.11 bonus] SQL INSERT malformed JSON into JSON col: Err(... "Conversion Error: Malformed JSON at byte 1 of input: unexpected character.  Input: \"{not valid json\"")
  ```
- **Takeaway:** B0 rejects `CREATE TABLE t (x JSON)` and `::JSON` casts offline, and automatically downloads `json.duckdb_extension` over the network when autoload/autoinstall are enabled. B1 compiles `json` in as `(BUILT-IN)` so both work completely offline, adding only +10 s (+0.5%) C++ compile time and +0.94 MiB stripped binary size. Bonus verification of research 44 Q1.11: `Appender::append_record_batch` into a `JSON` column **bypasses JSON syntax validation** and stores arbitrary malformed strings, whereas SQL `INSERT` rejects them.

### C3 — B1: Staging `Utf8` → `INSERT INTO t SELECT ..., s::JSON::VARIANT FROM staging`
- **Verdict:** **Confirmed** (all 21 valid JSON edge cases succeed in a single transaction and become true `VARIANT` values; none causes `INSERT` to fail; notable semantic shifts: keys are sorted, duplicate keys silently resolve last-key-wins, and top-level JSON `null` collapses with SQL `NULL`).
- **Code path:** `src/bin/checks.rs` (`check_c3`, compiled with `--features b1`) appends all 21 JSON strings as Arrow `Utf8` into `temp.staging_all` via `Appender::append_record_batch`, runs one transactional `INSERT INTO t_all SELECT id, label, s, s::JSON::VARIANT FROM staging_all`, then runs each case individually into `t`, checks `variant_typeof`, `IS NULL`, `::JSON::VARCHAR`, `::VARCHAR`, element types, `-0.0` sign bit (`1.0 / v::DOUBLE`), `i64::MIN`/`i64::MAX`, top-level `null` vs SQL `NULL`, and reads back in Python `duckdb 2.0.1` (`verify_py.py::check_c3`).
- **Decisive output (Rust B1 + Python 2.0.1):**
  ```text
  COMBINED INSERT (all 21 cases in one tx): OK
  null_in_array elements: [1]=Some("1")(UINT64), [2]=None(VARIANT_NULL), [3]=Some("3")(UINT64)
  numeric details: neg_zero=-0 (is_sign_negative=true, 1/v=-inf), 1.0_type=DOUBLE, 1_type=UINT64
  i64 roundtrip: min=-9223372036854775808 (ok=true), max=9223372036854775807 (ok=true)
  top-level null comparison: COUNT(*)=2 COUNT(v)=0 json_null_IS_NOT_DISTINCT_FROM_sql_null=true
  ```

  | Input case | `variant_typeof` | `IS NULL` | `v::JSON::VARCHAR` | Python native (`fetchall`) | Notes |
  | --- | --- | :---: | --- | --- | --- |
  | Nested obj/arr `{"user":...,"items":...}` | `OBJECT(items, user)` | `false` | `{"items":[{"id":1},...],"user":...}` | `dict` (`{'items': ..., 'user': ...}`) | True nested `VARIANT`; keys sorted |
  | Unsorted keys `{"z":1,"a":2,"m":3}` | `OBJECT(a, m, z)` | `false` | `{"a":2,"m":3,"z":1}` | `dict` (`{'a': 2, 'm': 3, 'z': 1}`) | **Key order not preserved** (sorted) |
  | Scalars `42`, `3.14`, `"hello"`, `true` | `UINT64`, `DOUBLE`, `VARCHAR`, `BOOL_TRUE` | `false` | `42`, `3.14`, `"hello"`, `true` | `int`, `float`, `str`, `bool` | All top-level JSON scalars preserved |
  | Empty `{}` and `[]` | `OBJECT()`, `ARRAY(0)` | `false` | `{}`, `[]` | `{}`, `[]` | Exact round-trip |
  | Null in array `[1,null,3]` | `ARRAY(3)` | `false` | `[1,null,3]` | `[1, None, 3]` | Element 2 is `VARIANT_NULL` |
  | Top-level `null` | `VARIANT_NULL` | **`true`** | `None` | `None` | **Collapses with SQL `NULL`** (`COUNT(v)=0`) |
  | `-0.0` | `DOUBLE` | `false` | `-0.0` | `float(-0.0)` | Negative zero sign bit preserved (`1/v=-inf`) |
  | `1.0` vs `1` | `DOUBLE` vs `UINT64` | `false` | `1.0` vs `1` | `float(1.0)` vs `int(1)` | Float and integer stay distinct |
  | `-9223372036854775808` / `9223372036854775807` | `INT64` / `UINT64` | `false` | exact | exact `int` | Non-negative ints store as `UINT64`, negative as `INT64` |
  | U+0000 (`"a\u0000b"`) & non-ASCII (`"héllo 🌍 日本語"`) | `VARCHAR` (and inside `OBJECT`) | `false` | `"a\u0000b"`, `"héllo 🌍 日本語"` | `'a\x00b'`, `'héllo 🌍 日本語'` | Both preserved intact (NUL re-escaped in `::JSON`) |
  | Duplicate key `{"a":1,"a":2}` | `OBJECT(a)` | `false` | `{"a":2}` | `{'a': 2}` | **Does not fail**; silently deduplicated, **last key wins** |
  | 128-deep object & 128-deep array | `OBJECT(a)`, `ARRAY(1)` | `false` | exact (`len=769`, `len=257`) | exact | Both succeed without stack/depth error |

  Review note: the first archive's `verify_py.py` read `variant_typeof`, `v::JSON::VARCHAR`, `v::VARCHAR` and `IS NULL` for all 21 cases, but fetched native Python values for 11 only. The addendum fetched all 21 natively, and each matched this table (section 8).

### C4 — B0 + `arrow-rs` `arrow.parquet.variant` appended into `VARIANT` column
- **Verdict:** **Confirmed (stored as an OBJECT of two BLOBs, NOT decoded as VARIANT).**
- **Code path:** `src/bin/c4_variant.rs` uses `parquet-variant-compute 60.2.0` (`json_to_variant`, matching `arrow 60.2.0`) to build a `VariantArray` carrying `ARROW:extension:name = "arrow.parquet.variant"` over `Struct(metadata: BinaryView, value: BinaryView)`, and separately builds a hand-constructed `Struct(metadata: Binary, value: Binary)` carrying the same extension metadata. Both are appended into `VARIANT` columns via `Appender::append_record_batch` and read back in Rust B0 and Python 2.0.1 (`verify_py.py::check_c4`).
- **Decisive output (Rust B0 + Python 2.0.1):**
  ```text
  parquet-variant-compute field: name=v ext=Some("arrow.parquet.variant") dtype=Struct([Field { name: "metadata", data_type: BinaryView }, Field { name: "value", data_type: BinaryView }])
  parquet-variant decoded row 0 in Rust: {"a": Int8(1)}
  append parquet-variant VariantArray (BinaryView) result: Ok(())
  t_pv row id=1 variant_typeof=OBJECT(metadata, value) v.a=None typeof(v.metadata)=Some("BLOB") typeof(v.value)=Some("BLOB") len(meta)=Some(5) len(val)=Some(7)
  append hand-built Binary StructArray (arrow.parquet.variant) result: Ok(())
  t_bin row 1: variant_typeof=OBJECT(metadata, value) v.a=None typeof(v.metadata)=Some("BLOB") typeof(v.value)=Some("BLOB")
  Python readback:
    t_pv: (1, 'OBJECT(metadata, value)', None, 'BLOB', 'BLOB', '{"metadata":"\\\\x11\\\\x01\\\\x00\\\\x01a","value":"\\\\x02\\\\x01\\\\x00\\\\x00\\\\x02\\\\x0C\\\\x01"}')
  ```
- **Takeaway:** `duckdb-rs 1.20001.0` / DuckDB `v2.0.1`'s Arrow appender ignores the `arrow.parquet.variant` Arrow extension type metadata and converts the underlying `Struct` directly into a DuckDB `VARIANT` object with keys `metadata` (BLOB) and `value` (BLOB). This holds for both `BinaryView` (native `parquet-variant-compute`) and `Binary` storage. The appender path **cannot** populate `VARIANT` objects from `arrow.parquet.variant`.

### C5 — B2 (optional): Temporary Parquet file with `arrow.parquet.variant` → `read_parquet(...)` → `VARIANT`
- **Verdict:** **Confirmed** (Parquet Variant values written by `arrow-rs` arrive as true DuckDB `VARIANT` objects offline with `duckdb/parquet` and no `json` extension; note `parquet-variant-json 60.2.0` rejected 128-deep nesting due to `serde_json`'s default recursion limit of 128).
- **Code path:** `src/bin/c5_parquet.rs` (`run_c5`, built in `target-b2` with `--features c5_parquet`, using `parquet = "=60.2.0"` with `["arrow", "arrow_canonical_extension_types", "variant_experimental"]` and `parquet-variant-compute = "=60.2.0"`). Encodes 17 JSON test cases via `json_to_variant`, writes a temporary Parquet file with `ArrowWriter`, loads it in B2 offline via `INSERT INTO t SELECT * FROM read_parquet(...)`, inspects `DESCRIBE`, `variant_typeof`, `v.a`, and reads back in Python `duckdb 2.0.1` (`verify_py.py::check_c5`).
- **Decisive output (Rust B2 + Python 2.0.1):**
  ```text
  parquet-variant-json REJECTED case[16] deep_128_obj: Invalid argument error: JSON format error: recursion limit exceeded at line 1 column 636
  wrote Parquet file /tmp/spike45_out/c5_input.parquet (2245 bytes, 16 rows)
  duckdb_extensions[parquet]: loaded=true installed=true
  read_parquet DESCRIBE: col=id type=BIGINT | col=label type=VARCHAR | col=v type=VARIANT
  row[00] simple_obj             variant_typeof=OBJECT(a)          v.a=Some("1") v::VARCHAR="{'a': 1}"
  row[01] nested_obj_arr         variant_typeof=OBJECT(items, user) v::VARCHAR="{'items': [{'id': 1}, {'id': 2}], 'user': {'name': alice, 'tags': [a, b]}}"
  row[02] unsorted_keys          variant_typeof=OBJECT(a, m, z)    v.a=Some("2")
  row[03] scalar_int             variant_typeof=INT8               v::VARCHAR="42"
  row[08] null_in_array          variant_typeof=ARRAY(3)           v::VARCHAR="[1, NULL, 3]"
  row[09] neg_zero               variant_typeof=DOUBLE             v::VARCHAR="-0.0"
  row[10] one_point_zero         variant_typeof=DOUBLE             v::VARCHAR="1.0"
  row[11] one_int                variant_typeof=INT8               v::VARCHAR="1"
  row[12] i64_min                variant_typeof=INT64              v::VARCHAR="-9223372036854775808"
  row[13] i64_max                variant_typeof=INT64              v::VARCHAR="9223372036854775807"
  row[14] nul_and_non_ascii_obj  variant_typeof=OBJECT(nul, utf8)  v::JSON='{"nul":"a\\u0000b","utf8":"héllo 🌍 日本語"}'
  row[15] duplicate_key          variant_typeof=OBJECT(a)          v.a=Some("2")
  direct simple_obj v.a: Ok((Some(1), "INT8"))
  ```
- **Takeaway:** Unlike the Arrow Appender (C4), DuckDB's `read_parquet` understands the Parquet Variant logical type (`DESCRIBE` reports `v VARIANT` directly) and populates real `VARIANT` objects offline with zero `json` extension. However, it requires: (1) `duckdb/parquet` (+65 C++ units, +157 s clean build, +2.93 MiB stripped binary, +9.94 MiB `libduckdb.a`), (2) the `parquet` Rust crate with its `variant_experimental` feature and compression deps (`zstd-sys`, `brotli`, `snap`, `lz4_flex`, `flatbuffers`), (3) writing/reading a temporary Parquet file per batch, and (4) working around `parquet-variant-json`'s 128-depth `serde_json` limit if 128-deep JSON must be accepted.

### C6 — B0 (no `json` extension): Fixed-shape Arrow `StructArray` → `transect.tables.definition VARIANT`
- **Verdict:** **Confirmed.**
- **Code path:** `src/bin/checks.rs` (`check_c6`) creates `transect.tables (namespace VARCHAR, name VARCHAR, definition VARIANT)`, constructs an Arrow `StructArray` with fields `kind` (`Utf8`), `tenant_scope` (`Utf8`), `tenant_levels` (`List<Utf8>`), `columns` (`List<Struct<name: Utf8, type: Utf8, required: Boolean>>`), `key` (`List<Utf8>`), and nullable `component` (`Struct<name: Utf8, version: nullable Utf8>`), appends 3 rows (`request_log` with version `"2.3.1"`, `job_state` with null `version`, `build_info` with null `component`) via `conn.appender_to_db("tables", "transect")?.append_record_batch(batch)`, and reads back in Rust B0 and Python 2.0.1 (`verify_py.py::check_c6`).
- **Decisive output (Rust B0 + Python 2.0.1):**
  ```text
  table ops.build_info:
    variant_typeof(definition) = OBJECT(columns, component, key, kind, tenant_levels, tenant_scope)
    component: variant_typeof=Some("VARIANT_NULL"), IS NULL=true
    component.version: variant_typeof=Some("VARIANT_NULL"), IS NULL=Some(true)
    tenant_levels=Some("[]") key=Some("[]")
  table ops.job_state:
    component: variant_typeof=Some("OBJECT(name, version)"), IS NULL=false
    component.version: variant_typeof=Some("VARIANT_NULL"), IS NULL=Some(true)
    tenant_levels=Some("[org]") key=Some("[job]")
  table ops.request_log:
    component: variant_typeof=Some("OBJECT(name, version)"), IS NULL=false
    component.version: variant_typeof=Some("VARCHAR"), IS NULL=Some(false)
    tenant_levels=Some("[org, env]") key=Some("[]")
    columns=Some("[{'name': path, 'required': true, 'type': text}, {'name': status, 'required': true, 'type': integer}, {'name': ms, 'required': false, 'type': float}]")
  Python readback (definition::JSON):
    ops.build_info:  {"columns":[{"name":"version","required":true,"type":"text"}],"component":null,"key":[],"kind":"time_series","tenant_levels":[],"tenant_scope":"tenant_free"}
    ops.job_state:   {"columns":[{"name":"job","required":true,"type":"integer"},{"name":"status","required":true,"type":"text"}],"component":{"name":"worker_lib","version":null},"key":["job"],"kind":"keyed_state","tenant_levels":["org"],"tenant_scope":"tenant_scoped"}
    ops.request_log: {"columns":[{"name":"path","required":true,"type":"text"},{"name":"status","required":true,"type":"integer"},{"name":"ms","required":false,"type":"float"}],"component":{"name":"acme_http_client","version":"2.3.1"},"key":[],"kind":"time_series","tenant_levels":["org","env"],"tenant_scope":"tenant_scoped"}
  ```
- **Takeaway:** Works cleanly in B0 with **no `json` extension**. Lists preserve element order (`["org","env"]`, `path → status → ms`); object keys are sorted alphabetically by `VARIANT`. Both a null `component` and a null `component.version` become `VARIANT_NULL`, which DuckDB treats as **both** JSON `null` inside the object (`"component":null`, `"version":null`) **and** SQL `NULL` when extracted (`IS NULL = true`, Python `None`). Navigating `definition.component.version` on a null `component` does not error — it returns `VARIANT_NULL` (`IS NULL = true`).

### C7 — B0 (offline, no `icu`): `TIMESTAMPTZ` write, checkpoint, reopen, and Python readback
- **Verdict:** **Confirmed.**
- **Code path:** `src/bin/checks.rs` (`check_c7`) creates `CREATE TABLE t (id BIGINT, _transect_observed_time TIMESTAMPTZ, ts TIMESTAMPTZ)`, appends Arrow `Timestamp(Microsecond, Some("UTC"))` values (`2026-12-08T10:00:00.123456Z`, epoch `0`, `-1_000_000` µs, and `NULL`), runs `CHECKPOINT`, closes, reopens offline in B0, reads `typeof`, `epoch_us`, and `::VARCHAR`, checks `duckdb_extensions()` for `icu`, probes `date_trunc` and `SET TimeZone`, and reads back in Python `duckdb 2.0.1` under both default `Etc/UTC` and `TZ=America/Los_Angeles` (`verify_py.py::check_c7`).
- **Decisive output (Rust B0 + Python 2.0.1):**
  ```text
  write + CHECKPOINT + close: OK
  row id=1 typeof=TIMESTAMP WITH TIME ZONE obs_us=1796724000123456 ts_us=Some(1796724000123456) obs_str="2026-12-08 10:00:00.123456+00"
  row id=2 ... ts_us=Some(0) ts_str=Some("1970-01-01 00:00:00+00")
  row id=3 ... ts_us=Some(-1000000) ts_str=Some("1969-12-31 23:59:59+00")
  row id=4 ... ts_us=None ts_str=None
  duckdb_extensions[icu]: loaded=false installed=false
  date_trunc('hour', timestamptz) without icu: Err(... "Extension Autoloading Error: ... icu.duckdb_extension not found")
  SET TimeZone = 'UTC' without icu: Err(... "Catalog Error: Setting with name \"TimeZone\" is not in the catalog, but it exists in the icu extension.")
  Python readback (default TZ):
    session TimeZone='Etc/UTC'
    row id=1 obs=(datetime, datetime.datetime(2026, 12, 8, 10, 0, 0, 123456, tzinfo=zoneinfo.ZoneInfo(key='Etc/UTC')))
    row id=4 ... ts=(NoneType, None, tzinfo=None)
  Python readback (TZ=America/Los_Angeles):
    session TimeZone='America/Los_Angeles'
    row id=1 obs=(datetime, datetime.datetime(2026, 12, 8, 2, 0, 0, 123456, tzinfo=zoneinfo.ZoneInfo(key='America/Los_Angeles')))
    after SET TimeZone='UTC', row 1 obs=datetime.datetime(2026, 12, 8, 10, 0, 0, 123456, tzinfo=zoneinfo.ZoneInfo(key='UTC'))
  ```
- **Takeaway:** Creating `TIMESTAMPTZ` columns, appending Arrow `Timestamp(Microsecond, Some("UTC"))`, checkpointing, closing, reopening, and reading back (`epoch_us`, `::VARCHAR`) require **no `icu` extension** (`loaded=false, installed=false`). Only timezone-aware calendar operations (`date_trunc`, `SET TimeZone`) need `icu`, which the client does not run. Python `duckdb 2.0.1` returns timezone-aware `datetime.datetime` objects in the session's `zoneinfo.ZoneInfo` representing the exact UTC instant (`None` for SQL `NULL`).

### C8 — B0: `UUID` via `FixedSizeBinary(16)` (`arrow.uuid`) and via `Utf8`
- **Verdict:** **Confirmed** (`FixedSizeBinary(16)` with `arrow.uuid` works; `Utf8` lowercase and uppercase also work and normalize to lowercase; invalid strings fail).
- **Code path:** `src/bin/checks.rs` (`check_c8`) creates `t_bin (id BIGINT, run_id UUID, parent_run_id UUID)` and `t_utf8 (id BIGINT, run_id UUID)`. Appends `FixedSizeBinary(16)` with `ARROW:extension:name = "arrow.uuid"` (including a `NULL` `parent_run_id`) to `t_bin`, and appends `Utf8` holding lowercase, uppercase (`0192F3A1-...`), `NULL`, and invalid (`"not-a-uuid"`) to `t_utf8`. Reads back in Rust B0 and Python 2.0.1 (`verify_py.py::check_c8`).
- **Decisive output (Rust B0 + Python 2.0.1):**
  ```text
  t_bin row id=1 typeof=UUID run_id="0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17" parent_run_id=Some("0192f3a0-9100-7a00-8001-2b4c6d8e0f10")
  t_bin row id=2 typeof=UUID run_id="0192f3a0-9100-7a00-8001-2b4c6d8e0f10" parent_run_id=None
  t_utf8 append (lower, UPPER, NULL): Ok(())
  t_utf8 row id=1 run_id=Some("0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17")
  t_utf8 row id=2 run_id=Some("0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17")
  t_utf8 row id=3 run_id=None
  t_utf8 append invalid string 'not-a-uuid': Err(... "type mismatch in AppendDataChunk, expected UUID, got VARCHAR for column 1")
  Python readback:
    t_bin: (1, UUID('0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17'), UUID('0192f3a0-9100-7a00-8001-2b4c6d8e0f10')) types=['int', 'UUID', 'UUID']
    t_utf8: (2, UUID('0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17')) types=['int', 'UUID']
  ```
- **Takeaway:** Both `FixedSizeBinary(16)` with `arrow.uuid` and `Utf8` strings append cleanly into `UUID` columns; uppercase UUID strings are accepted and canonicalized to lowercase; malformed strings are rejected by `AppendDataChunk`; Python returns native `uuid.UUID` objects (and `None` for `NULL`).

### C9 — B0: 80-character `_transect_tenant_<63-char level>` column name
- **Verdict:** **Confirmed.**
- **Code path:** `src/bin/checks.rs` (`check_c9`) creates a table with quoted column `"_transect_tenant_level_xxxx..."` (63-char level name, 80 chars total), appends 2 rows (`"acme_corp"`, `NULL`), queries the column, checks `information_schema.columns`, and reads back in Python 2.0.1 (`verify_py.py::check_c9`).
- **Decisive output:**
  ```text
  column name (80 chars): _transect_tenant_level_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
  row id=1 val=Some("acme_corp")
  row id=2 val=None
  information_schema.columns name len=80 exact_match=true
  Python DESCRIBE: col2 len=80 name='_transect_tenant_level_xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx' type='VARCHAR'
  ```
- **Takeaway:** DuckDB does not apply PostgreSQL's 63-byte identifier truncation; 80-character `_transect_tenant_<level>` names round-trip intact through DDL, Arrow Appender, SQL queries, catalog metadata, and Python.

### C10 — B0: Constraint-free keyed state upsert via (a) `DELETE ... USING` + `INSERT NOT EXISTS` and (b) `MERGE INTO`
- **Verdict:** **Confirmed** (both (a) and (b) work cleanly in B0 with no constraints or indexes).
- **Code path:** `src/bin/checks.rs` (`check_c10`) deduplicates each batch in Rust (`dedup_batch` keeping highest `_transect_position` per `(attribution, tenant_org, tenant_env, job)` slot), appends to `temp.staging` inside one transaction per batch, then runs either (a) `DELETE FROM job_state USING temp.staging` matching `IS NOT DISTINCT FROM` with `job_state._transect_position < s._transect_position` followed by `INSERT INTO job_state SELECT s.* ... WHERE NOT EXISTS (...)`, or (b) `MERGE INTO job_state AS t USING temp.staging AS s ON ... IS NOT DISTINCT FROM ... WHEN MATCHED AND t._transect_position < s._transect_position THEN UPDATE ... WHEN NOT MATCHED THEN INSERT ...`. Two batches test in-batch duplicates, NULL-tenant unattributed slots, newer updates, new slots, and stale older batches arriving after newer ones (both attributed pos `50 < 100` and unattributed NULL-slot pos `40 < 80`).
- **Decisive output:**
  ```text
  (a) DELETE...USING + INSERT NOT EXISTS (5 rows, matches_expected=true):
    ("attributed", Some("acme"), Some("prod"), 1, 30, "done")
    ("attributed", Some("acme"), Some("prod"), 2, 100, "done_new")
    ("attributed", Some("globex"), Some("staging"), 1, 12, "created")
    ("unattributed", None, None, 1, 35, "unattr_v3")
    ("unattributed", None, None, 2, 80, "unattr_new")
  (b) MERGE INTO (5 rows, matches_expected=true):
    ("attributed", Some("acme"), Some("prod"), 1, 30, "done")
    ("attributed", Some("acme"), Some("prod"), 2, 100, "done_new")
    ("attributed", Some("globex"), Some("staging"), 1, 12, "created")
    ("unattributed", None, None, 1, 35, "unattr_v3")
    ("unattributed", None, None, 2, 80, "unattr_new")
  ```
- **Takeaway:** Both patterns enforce one row per keyed slot without any index or constraint, group `NULL` tenant levels properly via `IS NOT DISTINCT FROM`, and prevent an older out-of-order batch from overwriting a newer `_transect_position`.

### C11 — Repeat bytes: closed-file stability, read-write no-op, killed-writer WAL recovery, and HTTP `PUT`
- **Verdict:** **Confirmed (with two important DuckDB file-identity caveats documented below).**
- **Review note:** the first archive held no code for the checkpoint, thread-count, 200k-row WAL, rename and fresh-creation probes below. The addendum ran each again, with its code and raw log (section 8). It reproduced the checkpoint, rename and fresh-creation results, and explained the checkpoint one from DuckDB's source. It did not reproduce the thread-count result for a large log: a 250k-row WAL of 250 batches, replayed into three row groups, recovered to different bytes with 2 or 4 threads, even twice at the same count, and to the same bytes only with 1 thread. The 200k-row probe below was a single insert whose rows DuckDB wrote to the file before the kill, so little was in its log.
- **Code path:** `c11_repeat_bytes.py` + `src/bin/checks.rs` (`c11-make`, `c11-ro`, `c11-rw-noop`, `c11-rw-query`, `c11-kill-writer`, `c11-recover`). Builds closed multi-table files (`transect.file`, `transect.producers`, `ops.request_log`, `ops.job_state`) in Rust B0 and Python `duckdb 2.0.1`, checks SHA-256 and `.wal` creation under `READ_ONLY`, `READ_WRITE` (no-op, query, `CHECKPOINT`, `FORCE CHECKPOINT`), kills a writer with `SIGKILL` mid-uncommitted-batch leaving a 269,909-byte `.wal` over 5,000 committed rows, recovers independent copies, and pushes a copy twice (plus a 1-bit mutated copy) over local HTTP `PUT` with streaming SHA-256.
- **Decisive output:**
  ```text
  rust_b0_closed: size=1060864 sha256=da50216820ed8ee0... wal_exists=False
    Rust READ_ONLY:   sha256 unchanged=True wal_exists=False (wal_exists_while_open=false)
    Python READ_ONLY: sha256 unchanged=True wal_exists=False (wal_while_open=False)
    rust-rw-noop / rust-rw-query / py-rw-noop / py-rw-query: changed=False (identical) wal_exists=False
    RW + CHECKPOINT / RW + FORCE CHECKPOINT: changed=False diffs=0
  py_201_closed: size=1060864 sha256=52e6a9d6a5bb09fe...
    All READ_ONLY and READ_WRITE (noop/query) opens in Rust & Python: changed=False wal_exists=False
  killed-writer recovery (SIGKILL=-9 mid-batch; main=12288 B, wal=269909 B):
    recovery 1 (Rust B0, dir rec1/store.duckdb):      count=5000 sum=12497500 size=798720 sha256=3a0e8dc329ad7f48... wal_left=False
    recovery 2 (Rust B0, dir rec2/store.duckdb, +1s): count=5000 sum=12497500 size=798720 sha256=3a0e8dc329ad7f48... wal_left=False
    recovery 3 (Python 2.0.1, rec3_py/store.duckdb):  count=5000 sum=12497500 size=798720 sha256=3a0e8dc329ad7f48...
    rec1 vs rec2 vs rec3 (and threads=1,2,4, plus a 200k-row multi-RG killed WAL): identical_bytes=True (0 diffs)
  Extra caveat probes:
    renamed before recovery (rep_0.duckdb vs rep_1.duckdb): 5 diff bytes at 0x3056..0x3065 (catalog basename) + 0x3005..0x3007 (block checksum)
    two fresh creations of identical data & filename:       24 diff bytes at 0x0..0x7 (header checksum) + 0x7c..0x8b (16-byte random database_identifier)
  Local HTTP PUT streaming SHA-256:
    PUT #1: status=201 sha256=da50216820ed8ee0... (matches local file=True)
    PUT #2: status=200 sha256=da50216820ed8ee0... (matches push #1=True)
    PUT #3 (1-bit flipped): status=409 error=digest_mismatch
  ```
- **Takeaway:**
  1. Once closed (`CHECKPOINT; close`), a DuckDB file's bytes do **not** change under `READ_ONLY` opens, `READ_WRITE` opens with no writes (nor even `CHECKPOINT`/`FORCE CHECKPOINT`), and no `.wal` is created. Repeated HTTP `PUT` pushes of that closed file produce identical streaming SHA-256 digests every time.
  2. Two recoveries of two copies of a `SIGKILL`-ed file + `.wal` produce **bit-for-bit identical** bytes (across Rust vs Python and time delays, and across `threads=1/2/4` for the 5,000-row log and the 200k-row single insert; a large log replayed into several row groups matched only with `threads=1`, section 8) **provided the file keeps the same filename**.
  3. **Two important caveats:** (a) DuckDB writes the database file basename (its catalog name) into the checkpoint metadata block (`0x3051`), so renaming a file *before* WAL recovery changes the recovered bytes; and (b) creating a fresh DuckDB file from scratch writes a random 16-byte `database_identifier` at header offsets `0x7c..0x8b`, so rebuilding the file for the same `(run_id, file_number)` will *never* match the original bytes — retries must always push the already-closed file.

## 4. Timings (T1 to T4)

All runs execute in isolated child processes on an idle CPU (2 vCPUs, 7.8 GiB RAM, KVM Linux VM); each table row is the **median of 3 runs** (`run_timings.py`, peak RSS measured per child via Linux `os.wait4` `ru_maxrss`). One commit per batch, followed by `CHECKPOINT`, a row count, and `close()`. T1 to T3 assert the count. T4 prints it without asserting, and `run_timings.py` keeps only the first trial's, which is the expected count in every T4 case.

### Workload shapes
- **Time-series (`T1`, `T2`, `T3`):** Research 34's 10-column event shape (`_transect_run_id UUID`, `_transect_position BIGINT`, `_transect_observed_time TIMESTAMPTZ`, `_transect_attribution VARCHAR`, `_transect_tenant_org VARCHAR`, `task_id VARCHAR`, `event VARCHAR`, `duration DOUBLE`, `success BOOLEAN`, `message VARCHAR`) plus `payload` holding a deterministic ~184-byte compact JSON object with 5 keys (`request_id`, `route`, `region`, `http_status`, `detail`): four strings and one integer, as `format_json_payload` in `src/lib.rs` writes them. The report first named `status`, `latency_ms` and `tags`, which that code does not write (corrected in review and in section 8). Generation-only baseline (Rust `RecordBatch` build, no DuckDB):
  - 100k rows: `0.123 s` (`811.8k rows/s`, RSS `10.5 MiB`) at batch 1k; `0.152 s` (`656.5k rows/s`, RSS `16.7 MiB`) at batch 10k.
  - 1M rows: `1.219 s` (`820.1k rows/s`, RSS `10.6 MiB`) at batch 1k; `1.436 s` (`696.2k rows/s`, RSS `16.6 MiB`) at batch 10k.
- **Keyed state (`T4`):** 9-column `job_state` table (`_transect_run_id`, `_transect_position`, `_transect_observed_time`, `_transect_attribution`, `_transect_tenant_org`, `_transect_tenant_env`, `job`, `status`, `message`) updated across **10,000 unique keyed slots** (95% attributed across 100 orgs × 2 envs, 5% unattributed `NULL`-tenant slots). Plain append retains all 100k / 1M rows; C10 (a) `DELETE+INSERT` and C10 (b) `MERGE INTO` deduplicate each batch in memory and finish with exactly `10,000` live rows in the trial whose count was kept.

### Results (median of 3 runs)

| Case | Build | Rows (final) | Batch | Median rows/s | Median total s | File size after close | Peak RSS |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `T1` json as `VARCHAR` | B0 | 100,000 (100k) | 1,000 | 61,188 | 1.634 s | 7.51 MiB | 66.2 MiB |
| `T1` json as `VARCHAR` | B1 | 100,000 (100k) | 1,000 | 65,416 | 1.529 s | 7.51 MiB | 67.2 MiB |
| `T1` json as `VARCHAR` | B0 | 100,000 (100k) | 10,000 | 121,033 | 0.826 s | 7.01 MiB | 77.9 MiB |
| `T1` json as `VARCHAR` | B1 | 100,000 (100k) | 10,000 | 132,979 | 0.752 s | 7.01 MiB | 79.4 MiB |
| `T1` json as `VARCHAR` | B0 | 1,000,000 (1M) | 1,000 | 58,653 | 17.049 s | 80.01 MiB | 301.9 MiB |
| `T1` json as `VARCHAR` | B1 | 1,000,000 (1M) | 1,000 | 57,255 | 17.466 s | 80.01 MiB | 306.8 MiB |
| `T1` json as `VARCHAR` | B0 | 1,000,000 (1M) | 10,000 | 124,861 | 8.009 s | 70.26 MiB | 227.7 MiB |
| `T1` json as `VARCHAR` | B1 | 1,000,000 (1M) | 10,000 | 123,413 | 8.103 s | 70.26 MiB | 228.1 MiB |
| `T2` json as `VARIANT` (staging C3) | B1 | 100,000 (100k) | 1,000 | 32,199 | 3.106 s | 5.26 MiB | 131.9 MiB |
| `T2` json as `VARIANT` (staging C3) | B1 | 100,000 (100k) | 10,000 | 42,420 | 2.357 s | 6.01 MiB | 173.7 MiB |
| `T2` json as `VARIANT` (staging C3) | B1 | 1,000,000 (1M) | 1,000 | 30,020 | 33.311 s | 38.76 MiB | 291.6 MiB |
| `T2` json as `VARIANT` (staging C3) | B1 | 1,000,000 (1M) | 10,000 | 44,201 | 22.624 s | 47.01 MiB | 480.2 MiB |
| `T3` json as `VARIANT` (Parquet C5) | B2 | 100,000 (100k) | 1,000 | 31,456 | 3.179 s | 4.76 MiB | 116.1 MiB |
| `T3` json as `VARIANT` (Parquet C5) | B2 | 100,000 (100k) | 10,000 | 46,753 | 2.139 s | 6.01 MiB | 150.8 MiB |
| `T3` json as `VARIANT` (Parquet C5) | B2 | 1,000,000 (1M) | 1,000 | 19,881 | 50.300 s | 52.01 MiB | 338.2 MiB |
| `T3` json as `VARIANT` (Parquet C5) | B2 | 1,000,000 (1M) | 10,000 | 38,396 | 26.045 s | 46.76 MiB | 379.4 MiB |
| `T4` keyed state — plain append | B0 | 100,000 (100k) | 1,000 | 91,688 | 1.091 s | 1.76 MiB | 56.1 MiB |
| `T4` keyed state — C10 (a) `DELETE+INSERT` | B0 | 100,000 (10k) | 1,000 | 40,993 | 2.439 s | 2.01 MiB | 76.9 MiB |
| `T4` keyed state — C10 (b) `MERGE INTO` | B0 | 100,000 (10k) | 1,000 | 15,590 | 6.414 s | 0.51 MiB | 71.1 MiB |
| `T4` keyed state — plain append | B0 | 100,000 (100k) | 10,000 | 219,183 | 0.456 s | 1.76 MiB | 56.6 MiB |
| `T4` keyed state — C10 (a) `DELETE+INSERT` | B0 | 100,000 (10k) | 10,000 | 114,846 | 0.871 s | 1.51 MiB | 70.2 MiB |
| `T4` keyed state — C10 (b) `MERGE INTO` | B0 | 100,000 (10k) | 10,000 | 30,734 | 3.254 s | 0.51 MiB | 62.6 MiB |
| `T4` keyed state — plain append | B0 | 1,000,000 (1M) | 1,000 | 92,117 | 10.856 s | 17.01 MiB | 149.8 MiB |
| `T4` keyed state — C10 (a) `DELETE+INSERT` | B0 | 1,000,000 (10k) | 1,000 | 42,093 | 23.757 s | 4.26 MiB | 97.7 MiB |
| `T4` keyed state — C10 (b) `MERGE INTO` | B0 | 1,000,000 (10k) | 1,000 | 9,278 | 107.777 s | 1.01 MiB | 91.7 MiB |
| `T4` keyed state — plain append | B0 | 1,000,000 (1M) | 10,000 | 244,484 | 4.090 s | 15.01 MiB | 150.3 MiB |
| `T4` keyed state — C10 (a) `DELETE+INSERT` | B0 | 1,000,000 (10k) | 10,000 | 189,210 | 5.285 s | 0.76 MiB | 93.4 MiB |
| `T4` keyed state — C10 (b) `MERGE INTO` | B0 | 1,000,000 (10k) | 10,000 | 18,644 | 53.636 s | 1.01 MiB | 87.2 MiB |

### Key Timing Takeaways
- **T1 (`VARCHAR`, B0 vs B1):** Adding `duckdb/json` changes nothing on `VARCHAR` appends (1M rows / 10k batch: `124.9k` vs `123.4k rows/s`, identical `70.26 MiB` file, `228 MiB` RSS).
- **T2 (`VARIANT` via B1 staging `s::JSON::VARIANT`) vs T1 (`VARCHAR`):** At 1M rows, `T2` is **1.9× slower** at batch 1k (`30.0k` vs `57.3k–58.7k rows/s`) and **2.8× slower** at batch 10k (`44.2k` vs `123.4k–124.9k rows/s`), and peaks at **2.1× RSS** at batch 10k (`480.2` vs `228.1 MiB`), **but produces 33%–52% smaller closed DuckDB files** (`38.76–47.01 MiB` vs `70.26–80.01 MiB`) because DuckDB shreds the repeated JSON keys/fields into typed `VARIANT` storage.
- **T3 (`VARIANT` via B2 temp Parquet) vs T2 (B1 staging):** At 1M rows, `T3` is **slower than `T2`** (`19.9k` vs `30.0k rows/s` at batch 1k; `38.4k` vs `44.2k rows/s` at batch 10k), requires `duckdb/parquet` (+157 s clean build, +2.93 MiB stripped binary, +9.94 MiB `libduckdb.a`), adds `parquet` (`variant_experimental`) + compression crates, writes a temp Parquet file per batch, and fails on 128-deep JSON in `parquet-variant-json 60.2.0`. At 1M rows its only clear advantage over `T2` is ~21% lower peak RSS at batch 10k (`379.4` vs `480.2 MiB`), with a marginally smaller file (`46.76` vs `47.01 MiB`). At 100k rows it beat `T2` on peak RSS at both batch sizes (`116.1` vs `131.9` and `150.8` vs `173.7 MiB`), on file size at batch 1k (`4.76` vs `5.26 MiB`) and on speed at batch 10k (`46.8k` vs `42.4k rows/s`).
- **T4 (keyed state: `DELETE+INSERT` vs `MERGE INTO`):** Although `EXPLAIN` confirms both use a `Hash Join` on the `IS NOT DISTINCT FROM` slot key (its code is in the addendum, section 8), `DELETE ... USING` + `INSERT NOT EXISTS` is **2.6×–10.1× faster** than `MERGE INTO` (`189.2k` vs `18.6k rows/s` at 1M / 10k batch; `42.1k` vs `9.3k rows/s` at 1M / 1k batch). `MERGE INTO` degrades super-linearly (`6.4 s → 107.8 s` for 10× rows at batch 1k). The addendum's `EXPLAIN ANALYZE` puts the growth inside `MERGE INTO`'s `Update` operator (section 8). Why that operator slows was not measured: the run's first explanation, that repeated in-place `UPDATE`s on the same 10,000 rowids accumulate DuckDB MVCC column update chains, is Inferred.

## 5. Prior Art (Bounded Repeat-Digest Checking)

- **Dates read:** 2026-12-11 (UTC) (2026-12-10 US Pacific).
- **Authorisation:** Read-only web research authorised by the maintainer for this ticket 45 spike.
- **Rule (`CONTEXT.md`, "Citing a comparable"):** A comparable **justifies** a proposal only when its authors state a rationale and that rationale's constraints fit Transect; otherwise it **informs** only.

### 5.1 Summary Matrix

| Comparable | Compares repeat content? | Bounded memory/window? | Behavior after bound expires | Verdict (`CONTEXT.md`) |
| --- | --- | --- | --- | --- |
| Amazon SQS FIFO | Only when body SHA-256 *is* the ID; explicit ID ignores body | Yes: fixed 5 minutes | Accepted as a new message (duplicate) | **Informs** |
| Apache Kafka idempotent producer | No (matches epoch + sequence range only) | Yes: last 5 batches/producer; PID idle expiry 24 h | Rejected or duplicated (the exception named in 5.2 is Unverified) | **Informs** |
| NATS JetStream (`Nats-Msg-Id`) | No (tracks `{id, seq, ts}` only) | Yes: sliding window, default 2 min (≤ stream `MaxAge`) | Accepted as a new message (duplicate) | **Informs** |
| Azure Service Bus duplicate detection | No (explicitly checks `MessageId` only) | Yes: sliding window, default 10 min (20 s – 7 days) | Accepted as a new message (duplicate) | **Informs** |
| Stripe idempotency keys (v1 & v2) | Yes (compares parameters; errors on mismatch) | Yes: ≥24 h (v1), 30 days (v2) | Treated as a brand-new request | **Justifies** mismatch check; **informs** window |
| AWS Builder's Library (`ClientToken`) | Yes (stores & checks initial parameters; errors on mismatch) | Yes: resource lifetime + grace interval | Treated as a new request (risk of late reuse) | **Justifies** mismatch check; **informs** bounding state and window policy |
| IETF `Idempotency-Key` draft `-09` | Optional (`MAY` store payload fingerprint; `422` on mismatch) | Optional (`MAY` expire keys; `SHOULD` document policy) | Unspecified / treated as first-time request | **Justifies** risk of skipping check; **informs** expiry & status code |
| Amazon S3 checksums & conditional writes | Checksums verify transit integrity; `If-None-Match: *` rejects any existing key (`412`) without comparing bytes | No time window (tied to stored object's lifetime) | N/A while object exists (deleted key can be recreated) | **Informs** |
| OCI Distribution Spec v1.1.1 | Yes (content-addressed by cryptographic digest; `400 DIGEST_INVALID`) | No time window (digest is the artifact's permanent key) | N/A while artifact exists | **Informs** |

### 5.2 Per-Comparable Findings

#### 1. Amazon SQS FIFO (Content-Based Deduplication & 5-Minute Window)
- **What it does:** SQS FIFO deduplicates `SendMessage` over a fixed, non-configurable 5-minute deduplication interval (continuing even after a message is received and deleted). With `ContentBasedDeduplication` enabled and no explicit ID provided, SQS hashes the message body (not attributes) with SHA-256 to derive `MessageDeduplicationId`. When an explicit `MessageDeduplicationId` is provided, it overrides content hashing and SQS drops repeats matching that ID inside 5 minutes without comparing bodies.
  - Primary sources (read 2026-12-11 UTC): [Using the message deduplication ID](https://docs.aws.amazon.com/AWSSimpleQueueService/latest/SQSDeveloperGuide/using-messagededuplicationid-property.html), [Exactly-once processing](https://docs.aws.amazon.com/AWSSimpleQueueService/latest/SQSDeveloperGuide/FIFO-queues-exactly-once-processing.html), [When to provide a message deduplication ID](https://docs.aws.amazon.com/AWSSimpleQueueService/latest/SQSDeveloperGuide/providing-message-deduplication-id.html).
- **Stated why:** AWS states deduplication prevents duplicate delivery when retrying `SendMessage` within the 5-minute interval, and explicitly tells callers to pass an explicit ID when retries intentionally alter body content (e.g. a retry counter) or when identical bodies must stay distinct. **No stated rationale found** in these three SQS Developer Guide pages for fixing the window at 5 minutes or for not comparing bodies when an explicit ID is supplied.
- **Inferred why:** *Inferred:* A fixed 5-minute window bounds broker-side deduplication index size at multi-tenant scale under the assumption that transient send retries finish within minutes; body-hashing removes client ID-generation boilerplate when bodies are naturally unique.
- **Constraints:** Transient managed message queue; short client retry loops; consumers delete messages after processing.
- **Costs and dissent:** Retries after 5 minutes are silently duplicated; content-based hashing drops distinct messages that happen to share identical bodies within 5 minutes and ignores attributes. Contrasts with Stripe and AWS Builder's Library (`ClientToken`), which check parameters against an explicit key. AWS's Builder's Library argues against deriving a token from request content; none of the cited Stripe pages does, though Stripe suggests a random key such as a V4 UUID (corrected in review).
- **Fit to Transect:** Transect already has an explicit logical key `(run_id, file_number)`. Because Transect's client retries forever with up to 60 s backoff (ticket 40), a 5-minute window expires after only ~5 retries during a short outage. **Informs** only.

#### 2. Apache Kafka Idempotent Producer (KIP-98)
- **What it does:** Brokers track `(producerId, producerEpoch)` per partition in `ProducerStateEntry`, keeping `BatchMetadata` (sequence range, offset, timestamp — **no payload bytes or digest**) for only the `NUM_BATCHES_TO_RETAIN = 5` most recent batches (`ProducerStateEntry.java`, lines 31–36, 129–139; `UnifiedLog.java`, lines 1411–1422). A retried batch matching one of those 5 sequence ranges returns the cached offset without re-appending or comparing content. Idle producer IDs expire after `producer.id.expiration.ms` (default 86,400,000 ms = 24 hours, or sooner if topic retention deletes the last write; `TransactionLogConfig.java`, lines 56–60; `ProducerStateManager.java`, lines 329–344).
  - Primary sources (read 2026-12-11 UTC, Apache Kafka tag `4.4.0`): [`ProducerStateEntry.java`](https://raw.githubusercontent.com/apache/kafka/4.4.0/storage/src/main/java/org/apache/kafka/storage/internals/log/ProducerStateEntry.java), [`UnifiedLog.java`](https://raw.githubusercontent.com/apache/kafka/4.4.0/storage/src/main/java/org/apache/kafka/storage/internals/log/UnifiedLog.java), [`ProducerConfig.java`](https://raw.githubusercontent.com/apache/kafka/4.4.0/clients/src/main/java/org/apache/kafka/clients/producer/ProducerConfig.java), [`TransactionLogConfig.java`](https://raw.githubusercontent.com/apache/kafka/4.4.0/transaction-coordinator/src/main/java/org/apache/kafka/coordinator/transaction/TransactionLogConfig.java), [`ProducerStateManager.java`](https://raw.githubusercontent.com/apache/kafka/4.4.0/storage/src/main/java/org/apache/kafka/storage/internals/log/ProducerStateManager.java).
- **Stated why:** `ProducerConfig.java` (lines 304–305) states in-flight requests are capped at 5 *"because broker only retains at most 5 batches for each producer"*. `TransactionLogConfig.java` (lines 58–60) states setting `producer.id.expiration.ms` at or above `delivery.timeout.ms` *"can help prevent expiration during retries and protect against message duplication"*. **No stated rationale found** in those Kafka `4.4.0` files for omitting payload hash checks on duplicate sequence ranges.
- **Inferred why:** *Inferred:* Caching 5 small metadata structs per active producer keeps partition memory tiny and snapshot recovery fast; omitting content checks trusts the producer never to mutate an already-built in-flight batch.
- **Constraints:** Ordered append-only partition log; bounded in-flight pipeline (≤5); broker-assigned session PIDs; bounded client `delivery.timeout.ms`.
- **Costs and dissent:** Cannot detect a buggy producer reusing a sequence range with altered bytes; if a PID expires while a producer is paused or partitioned longer than `producer.id.expiration.ms`, late retries either fail or duplicate. The run named the failure `OutOfOrderSequenceException` (in TV2), which none of the five cited files documents (review): Unverified. Contrasts with Stripe and IETF `Idempotency-Key`, which verify payload consistency.
- **Fit to Transect:** Transect has only 1 push in flight per process, but **no** `delivery.timeout.ms` — retries continue forever (and swept files can be retried after pod restarts). Kafka's own doc highlights why expiry must exceed the client's retry horizon, which cannot be fixed as a short constant when retries are unbounded. **Informs** only.

#### 3. NATS JetStream Duplicate Window (`Nats-Msg-Id`)
- **What it does:** Each stream maintains an in-memory map (`ddmap`) and expiry queue (`ddarr`) of `ddentry{id, seq, ts}` keyed solely by the `Nats-Msg-Id` header — **storing no payload hash or bytes** (`server/stream.go`, lines 1685–1698, 5701–5729, 7126–7140). The default window is `StreamDefaultDuplicatesWindow = 2 * time.Minute` (line 1935), configurable up to stream `MaxAge` or server limits (lines 2037–2065). A repeat inside the window returns `PubAck` with the original `seq` and `"duplicate": true` without storing or inspecting the body; once `purgeMsgIds()` evicts an entry after the window, a later message with the same `Nats-Msg-Id` is stored again as a new message.
  - Primary sources (read 2026-12-11 UTC): [NATS JetStream Publishing](https://docs.nats.io/learn/jetstream/publishing), [Your first stream](https://docs.nats.io/learn/jetstream/your-first-stream), [`nats-io/nats-server` `v2.15.3` `server/stream.go`](https://raw.githubusercontent.com/nats-io/nats-server/v2.15.3/server/stream.go).
- **Stated why:** NATS docs state deduplication protects against retries after a lost ack (*"a timeout can fire after the server stored the message, with only the ack lost"*). **No stated rationale found** in `docs.nats.io` or `server/stream.go` for omitting payload hashes or choosing a 2-minute default.
- **Inferred why:** *Inferred:* Keeping only `{id, seq, ts}` in RAM for a short window bounds memory and lets `rebuildDedupe()` reconstruct the map rapidly from the stream tail on restart, assuming immediate network retries.
- **Constraints:** In-memory/file Raft stream handling high message rates; short publisher retry windows.
- **Costs and dissent:** Memory scales with messages-per-window; a retry after window expiry silently duplicates; a reused `Nats-Msg-Id` with different payload inside the window is silently acknowledged and dropped. Contrasts with Stripe and IETF `Idempotency-Key`.
- **Fit to Transect:** A 2-minute sliding window expires after ~2–3 Transect retries during an outage, and NATS provides no byte-level sanity check. **Informs** only.

#### 4. Azure Service Bus Duplicate Detection
- **What it does:** Tracks application-controlled `MessageId` (plus `PartitionKey` if partitioned) over a configurable sliding history window: default 10 minutes, minimum 20 seconds, maximum 7 days. Repeats with the same `MessageId` inside the window succeed and are silently dropped; repeats after the window are accepted as new messages. Explicitly ignores all message content outside `MessageId`.
  - Primary sources (read 2026-12-11 UTC): [Duplicate detection in Azure Service Bus](https://learn.microsoft.com/en-us/azure/service-bus-messaging/duplicate-detection) (updated 2026-10-13), [AMQP 1.0 protocol guide](https://learn.microsoft.com/en-us/azure/service-bus-messaging/service-bus-amqp-protocol-guide), [Transactional Outbox Pattern](https://learn.microsoft.com/en-us/azure/architecture/databases/guide/transactional-out-box-cosmos) (updated 2026-11-27).
- **Stated why:** Microsoft states duplicate detection resolves lost acknowledgements and sender restarts, explicitly states *"No other parts of the message other than the MessageId are considered"*, and explicitly states why the window is bounded and kept small: window size *"directly impact[s] the queue (and topic) throughput"* because all recorded IDs must be matched against each new send. Microsoft's Outbox guide further states that because messages resent after window expiry are accepted as new, *"consumers must still process messages idempotently."* **No stated rationale found** for omitting body comparison.
- **Inferred why:** *Inferred:* Indexing `MessageId` alone avoids hashing arbitrary payloads on a shared broker hot path and minimizes lookup storage.
- **Constraints:** High-throughput managed message queue where duplicate lookup sits in the hot path; downstream consumers handle long-horizon idempotency.
- **Costs and dissent:** Hard 7-day cap; throughput cost for large windows; silent drop of a mismatched payload reusing `MessageId` within the window; silent duplication after the window. Contrasts with Stripe and AWS Builder's Library.
- **Fit to Transect:** Microsoft's stated cost-vs-window trade-off and explicit warning about post-window duplicates directly frame Transect's design: a bounded cache works cleanly only if it bounds the *hash sanity-check* while durable `(run_id, file_number)` tracking (or downstream deduplication) handles late repeats. **Informs** only.

#### 5. Stripe Idempotency Keys (API v1 & v2) and AWS Builder's Library (`ClientToken`)
- **What they do:**
  - **Stripe:** Clients attach `Idempotency-Key` (UUID recommended). Stripe **compares incoming request parameters against the original request** and rejects mismatches with `idempotency_error`, `409` in API v2 as the cited v2 page shows. The run also gave `400` for v1, which none of the four cited Stripe pages says (review): Unverified. Keys are pruned after a bounded retention period: **≥24 hours** in API v1, extended to **30 days** in API v2; reuse after pruning executes as a new request.
  - **AWS (`ClientToken` / Builder's Library):** Services store the caller's unique request token together with initial request parameters. Reusing a token with altered parameters returns a validation error. Retention is bounded (e.g. EC2 keeps tokens for the resource's lifetime plus a grace interval).
  - Primary sources (read 2026-12-11 UTC): [Stripe API Reference: Idempotent requests](https://docs.stripe.com/api/idempotent_requests), [Stripe API v2 overview](https://docs.stripe.com/api-v2-overview), [Stripe API v2 `409 idempotency_error`](https://docs.stripe.com/api/v2/data/report-runs/create?api-version=2026-10-28.preview), [Stripe blog: Designing robust and predictable APIs with idempotency](https://stripe.com/blog/idempotency), [AWS Builder's Library: Making retries safe with idempotent APIs](https://aws.amazon.com/builders-library/making-retries-safe-with-idempotent-APIs/) (Malcolm Featonby).
- **Stated why:**
  - Stripe states the idempotency layer compares incoming parameters *"to prevent accidental misuse."*
  - Malcolm Featonby (AWS Principal Engineer) states on parameter mismatch: *"it is safest to assume that the customer intended a different outcome"*, warranting a mismatch error; and on bounding retention: *"it's impractical to retain that knowledge indefinitely"* (citing storage and late-collision risks), so AWS scopes retention to resource lifetime plus a late-arrival interval.
- **Constraints:** Financial and cloud control-plane mutation APIs where accidental key reuse with different parameters causes real damage, and where retries are bounded or tied to resource lifetime.
- **Costs and dissent:** Storing parameters/digests and cached responses adds complexity; Featonby explicitly cautions that *"that complexity is not right for all solutions."* Stripe's expansion from 24 hours (v1) to 30 days (v2) illustrates that short expiry windows hurt longer-lived retry workflows. Contrasts with Kafka, NATS, and Azure Service Bus (which skip payload checks).
- **Fit to Transect:** The stated rationale for catching accidental key reuse with changed payloads fits Transect's immutable pushed files directly — hashing a streaming `PUT` body with SHA-256 and keeping 32 bytes per entry is far simpler than comparing arbitrary structured JSON parameters. However, Transect's unbounded retries mean expiring *repeat recognition* itself would cause duplicate ingestion, whereas bounding only the *digest cache* degrades safely. Under `CONTEXT.md`'s rule, Stripe and AWS Builder's Library **justify** the content-mismatch sanity check, and **inform** bounding state and the retention window policy. AWS's stated reason for bounding, "it's impractical to retain that knowledge indefinitely", is for expiring the whole record, which Transect does not do (5.3), so it does not fit a bounded set of hashes (corrected in review).

#### 6. IETF `Idempotency-Key` HTTP Header Field (`draft-ietf-httpapi-idempotency-key-header-09`)
- **What it does:** Defines an optional server-side **idempotency fingerprint** (section 2.4, explicitly listing *"Checksum of the entire request payload"*) stored alongside the key, plus an optional documented expiration policy (section 2.3). Matching key + matching fingerprint replays the completion response; matching key + mismatched fingerprint `SHOULD` return `422 Unprocessable Content`; concurrent in-flight retry `SHOULD` return `409 Conflict`.
  - Primary source (read 2026-12-11 UTC): [`draft-ietf-httpapi-idempotency-key-header-09.txt`](https://www.ietf.org/archive/id/draft-ietf-httpapi-idempotency-key-header-09.txt) (published 2026-11-21, sections 2.3–2.7, lines 200–410).
- **Stated why:** Section 2.4 (lines 208–210, 233–234) states fingerprints exist *"in order to detect a key being reused with a different request"*, warning that without fingerprints a resource *"cannot detect a key reused with a different payload"*. Section 2.3 (lines 202–203) states expiry lets a resource *"purge or delete a key upon its expiry."*
- **Constraints:** General HTTP APIs adding idempotency to `POST`/`PATCH` with client-generated keys.
- **Costs and dissent:** Fingerprinting is optional (`MAY`). *Inferred*, since no quoted passage states it: because of compute and state overhead. Returning `422` conflicts with Transect ticket 40's refusal contract if paired with `{"refused": true, ...}` (which would delete the file and drop its rows).
- **Fit to Transect:** Section 2.4's stated rationale **justifies** noting the exact failure mode that byte comparison catches (reused `(run_id, file_number)` with altered payload). On status codes and expiry policy, it **informs** only (Transect's non-loss posture favors `409 Conflict` or `500` — an ordinary failure — over a `422` refusal body).

#### 7. Amazon S3 Checksums and Conditional Writes
- **What it does:** S3 validates per-upload checksums (`CRC64NVME` default, `SHA256`, etc.) against transmitted bytes (`BadDigest` on mismatch) and stores the checksum permanently in object metadata. Plain `PutObject` overwrites silently (`200 OK`). With `If-None-Match: *`, S3 atomically rejects any write to an already-existing key with `412 Precondition Failed` (or `409 Conflict` on concurrent delete/race) for the object's entire lifetime, **without** comparing bytes to treat an identical retry as `200 OK`.
  - Primary sources (read 2026-12-11 UTC): [Conditional writes](https://docs.aws.amazon.com/AmazonS3/latest/userguide/conditional-writes.html), [Checking object integrity](https://docs.aws.amazon.com/AmazonS3/latest/userguide/checking-object-integrity.html), [Checking integrity for uploads](https://docs.aws.amazon.com/AmazonS3/latest/userguide/checking-object-integrity-upload.html), [`PutObject` API](https://docs.aws.amazon.com/AmazonS3/latest/API/API_PutObject.html).
- **Stated why:** Checksums verify *"data integrity was maintained during transit"* and at rest; `If-None-Match: *` *"prevents overwrites of existing data"*. **No stated rationale found** in these pages for why `If-None-Match: *` does not compare checksums to confirm identical retries.
- **Inferred why:** *Inferred:* Strictly following HTTP `If-None-Match` preconditions keeps object-store writes simple and avoids conflating client retries with conflicting writers; co-locating the checksum with object metadata avoids a separate bounded history store.
- **Constraints:** Durable object store retaining whole objects; concurrent writers; callers can `HeadObject` on `412` to compare stored checksums.
- **Costs and dissent:** Returning `412` on a lost-ack retry forces client-side reconciliation (the exact caller-complexity cost AWS Builder's Library warns against).
- **Fit to Transect:** Useful architecture signal for a real collector staging files in S3/object storage (object metadata carries the SHA-256 at zero extra index cost while staged), and separates transit checksums from repeat-identity comparison. **Informs** only.

#### 8. OCI Distribution Specification v1.1.1 (Content Digests)
- **What it does:** Blobs and digest-addressed manifests are pushed with their cryptographic digest (`PUT <location>?digest=<digest>` or `PUT /v2/<name>/manifests/<digest>`). The registry computes the digest of the uploaded bytes, rejects mismatches with `400 Bad Request` (`DIGEST_INVALID`, `code-4`), stores exact bytes verbatim, and returns `201 Created` with `Docker-Content-Digest`. Identical concurrent/repeat uploads are safely deduplicated forever while stored, with no bounded time window.
  - Primary source (read 2026-12-11 UTC): [`opencontainers/distribution-spec` `v1.1.1` `spec.md`](https://raw.githubusercontent.com/opencontainers/distribution-spec/v1.1.1/spec.md) (lines 68–76, 86–114, 263–319, 454–490, 815).
- **Stated why:** Use cases (lines 86–114) state digests verify downloaded/uploaded content matches its manifest and let registries *"securely only store one copy ... since the computed digests match."*
- **Constraints:** Content-addressed artifact store where the client computes the hash up front and addresses the object by hash.
- **Costs and dissent:** Requires pre-hashing on the client before upload and strict byte immutability; mutable tags (`manifests/<tag>`) overwrite without conflict.
- **Fit to Transect:** Transect addresses files by logical `(run_id, file_number)` rather than digest, so OCI's addressing model does not directly transfer. Its stated safe-deduplication rationale still depends on byte immutability (verified in C11 below). **Informs** only.

### 5.3 What a Bounded Hash Set Means for Transect's Forever-Retry Model

This section is the run's own analysis, not a comparable's. What it says of Transect is Inferred, and no comparable above keeps a bounded set of hashes apart from the record of stored files, so none justifies the rule it leads to. The maintainer chose that rule after this run, in ticket 45 ("Both; the collector may bound").

Transect's settled rules (ticket 40) create a sharp distinction that the messaging-broker comparables (SQS, NATS, Azure Service Bus, Kafka) do **not** have: a Transect client retries a pushed file **forever** (exponential backoff capped at 60 s) until confirmed, refused, or deleted at a local disk limit, and a sweeping parent may retry a leftover file much later after a crash or outage.

Two very different designs sit behind "store a bounded set of recent hashes":

1. **Separating durable repeat-recognition from a bounded recent-hash cache (safe degradation).**
   - The receiver already has to know whether `(run_id, file_number)` was previously stored in order to honor ticket 40's settled idempotent repeat rule.
   - If the receiver keeps only a bounded recent set (e.g., an LRU of `N` entries or a sliding time window) of `(run_id, file_number) -> sha256`, then:
     - **Repeat arrives while hash is still cached** (the overwhelming majority of lost-ack retries, which arrive within 1–60 seconds): compare streamed SHA-256 against the cached digest. Match → `200 OK`; mismatch → fail loudly (e.g. `409 Conflict` or `500`, which keeps the file under ticket 40/43 instead of silently dropping it).
     - **Repeat arrives after the hash has been evicted from the bounded cache** (e.g. after a long collector outage or delayed sweep): if `(run_id, file_number)` is still known as confirmed in durable state, the receiver falls back cleanly to confirming (`200 OK`) without byte comparison — degrading to ticket 40's current rule rather than rejecting a valid retry or double-ingesting it.
2. **Bounding `(run_id, file_number)` tracking itself (unsafe for exactly-once ingestion).**
   - As SQS, NATS, Azure Service Bus and Stripe demonstrate, whenever the **key itself** expires before a retry arrives, the receiver treats the repeat as a brand-new first store (`201 Created`) and ingests the file's rows a second time. Kafka, in the same case, either rejects the retry or duplicates it (5.2, item 2). That only remains safe if downstream storage deduplicates rows by `(_transect_run_id, _transect_position)` (not guaranteed for append-only time-series ingestion).
3. **Practical cost note:** At 32 bytes per SHA-256 digest, 100,000 recent entries take ~6–8 MiB in memory (including map overhead and 16-byte UUID + 8-byte file number), and even storing the 32-byte digest *durably* alongside every confirmed `(run_id, file_number)` row adds only ~32 MiB per million files — meaning a receiver that already maintains a durable confirmed-file table pays almost nothing to keep the digest permanently, while a receiver that wants a purely in-memory recent-hash check gets safe degradation only if repeat-existence outlives the hash cache.
4. **Immutability precondition (see C11 above):** Byte comparison is only free of false positives if a closed file's bytes never change between the first push and any retry (including `READ_ONLY` sweeping and crash recovery). See C11 above for the empirical DuckDB `v2.0.1` results and the two filename/fresh-file caveats.

## 6. What Could Not Be Run and Why

- **Every requested build (B0, B1, B2), check (C1–C11, including optional C5), timing suite (T1–T4, including optional T3, 3 runs each), Python `duckdb 2.0.1` readback, and prior-art check ran to completion.** Nothing was skipped.
- **Two minor methodological notes:**
  1. `/usr/bin/time` is not installed on this VM; per-child peak RSS for all timing runs was captured directly via Linux `os.wait4(pid, 0)` (`rusage.ru_maxrss / 1024.0` MiB) in `run_timings.py`, avoiding parent-process RSS contamination.
  2. B0's initial clean `cargo build` completed `liblibduckdb_sys.rlib` (`2127.32 s`) and then received `SIGPIPE` when its parent shell wrapper hit a 10-minute tool timeout; the remaining `duckdb` + `build_probe` link ran immediately afterward in `10.90 s` (combined `2138.22 s`), while B1 (`2141.41 s`) and B2 (`2295.41 s`) each ran uninterrupted via `nohup build_single.sh`.

## 7. What the run found that the questions had wrong or left out

1. **B1 (`duckdb/json`) build/size overhead is nearly negligible.** Enabling `duckdb/json` in B1 added only **+11 C++ `.o` units**, **+10.1 s (+0.5%) C++ compile time**, and **+0.94 MiB (+1.6%) stripped binary size** over B0 (`59.24` vs `58.31 MiB`). Build/size cost is therefore not a strong argument against `duckdb/json`; the real trade-off between `VARCHAR` (T1) and `VARIANT` (T2) is **write throughput & peak RSS** (T2 is 1.9×–2.8× slower and up to 2.1× peak RSS at 10k batch) versus **file size & query ergonomics** (T2 shrinks 1M-row files by **33%–52%** and exposes native `VARIANT` objects).
2. **`C3` edge cases — top-level JSON `null` collapses with SQL `NULL`, while duplicate keys do not fail.**
   - In `s::JSON::VARIANT`, top-level JSON `'null'` becomes `VARIANT_NULL` with `IS NULL = true`, `COUNT(v) = 0`, and `v::JSON = None` — **indistinguishable from SQL `NULL`** (whereas `VARCHAR` preserves `'null'` vs SQL `NULL`).
   - Duplicate keys (`{"a":1,"a":2}`) do **not** cause `INSERT` to fail in DuckDB `2.0.1`; they silently deduplicate (**last key wins**, `{"a":2}`), and object keys are sorted alphabetically.
3. **`C5` Parquet Variant route works offline, but fails 128-deep JSON in `parquet-variant-json` and is slower than `T2` at 1M rows.** At 100k rows it was mixed: slower than `T2` at batch 1k (`31.5k` vs `32.2k rows/s`) but faster at batch 10k (`46.8k` vs `42.4k`), with lower peak RSS and a smaller or equal file at both (section 4). Although DuckDB's `read_parquet` decodes `arrow.parquet.variant` into real `VARIANT` objects without the `json` extension, `parquet-variant-json 60.2.0` rejects 128-deep nesting (`serde_json` default recursion limit 128), `T3` is slower than `T2` at 1M rows (`19.9k–38.4k` vs `30.0k–44.2k rows/s`), and B2 adds +157 s compile time, +2.93 MiB stripped binary, temp Parquet I/O, and the `parquet` crate's `variant_experimental` feature.
4. **`C10` / `T4`: `MERGE INTO` is 2.6×–10.1× slower than `DELETE ... USING` + `INSERT NOT EXISTS` in DuckDB `2.0.1`.** Both satisfy all C10 correctness invariants (including `NULL`-tenant slots and out-of-order batches) and both plan a `Hash Join` (section 8), yet `MERGE INTO` degrades super-linearly under repeated updates to the same 10k slots (`107.8 s` vs `23.8 s` at 1M / 1k batch; `53.6 s` vs `5.3 s` at 1M / 10k batch). The addendum measured the growth inside `MERGE INTO`'s `Update` operator; that in-place `UPDATE` builds MVCC column update chains is Inferred, not measured (section 8).
5. **`C11` repeat-bytes immutability holds for closed files and same-filename WAL recovery — with two DuckDB binary traps.**
   - Closed files are strictly byte-stable under `READ_ONLY`, `READ_WRITE` (no-op, query, `CHECKPOINT`, `FORCE CHECKPOINT`), and repeated HTTP `PUT` pushes, and independent WAL recoveries of copies of the same `SIGKILL`-ed file produce bit-for-bit identical bytes for a small log, or with one thread (a large log replayed into several row groups did not, with 2 or 4 threads; section 8), **when keeping the same filename**.
   - **Trap 1 (catalog basename):** DuckDB serializes the database filename stem into the checkpoint metadata block (`0x3051`); renaming a crashed file *before* WAL recovery changes the resulting SHA-256.
   - **Trap 2 (random header ID):** Creating a fresh DuckDB file from the same logical rows always writes a fresh random 16-byte `database_identifier` (`0x7c..0x8b`), so retries must always upload the already-closed file rather than rebuilding it.
6. **Bounded repeat-hash set vs Transect's forever-retry contract.** Messaging brokers with bounded deduplication windows (SQS, NATS, Azure Service Bus, Kafka) expire the *key itself*; SQS, NATS and Azure Service Bus then silently duplicate late retries, and Kafka rejects or duplicates them. Because Transect retries forever (up to 60 s backoff), a bounded recent-hash set is only safe if it bounds *byte-comparison* separately from durable `(run_id, file_number)` tracking (degrading cache misses to unverified `200 OK`); alternatively, storing the 32-byte SHA-256 durably alongside each confirmed `(run_id, file_number)` costs only ~32 MiB per million files.
7. **`C2` / `Q1.11` bonus:** `Appender::append_record_batch` into a DuckDB `JSON` column **bypasses JSON syntax validation** and stores malformed text (`"{not valid json"`), whereas SQL `INSERT` rejects it — confirming research 44 Q1.11 empirically.
8. **Offline extension configuration in `duckdb-rs 1.20001.0`:** Calling `Config::default().enable_autoload_extension(false)` sets **both** `autoload_known_extensions=0` and `autoinstall_known_extensions=0` at open time (no SQL `SET` statements required); pairing it with an empty `extension_directory` prevents pre-cached extensions on disk from loading.

## 8. Addendum after the first review

Both reviewers at the first key moment found results above with no code or raw output in the first archive. The run was asked for them, and wrote this addendum on 2026-12-11 (UTC), reusing its builds. Its scripts and raw logs are in the second archive (`45-spike-src2.tar.gz`). The text below is the run's, restyled; where it says a result was reproduced, its log backs it.

### 8.1 Claims the first archive did not back

The first archive (`45-spike-src.tar.gz`) contained the Rust/Python source files, `metrics_B1.txt`, `metrics_B2.txt`, and `timings_results.json`, **but omitted raw execution logs for Sections 3 and 4, `metrics_B0.txt`, and the scripts/logs for several inline probes**. Every unbacked claim in Sections 2 (B0 build), 3 (C1–C11), and 4 (T1–T4) is listed below with the script and raw log in `45-spike-src2.tar.gz` that now back it (or its exact reproduction status).

| Findings section / claim | Gap in first archive (`45-spike-src.tar.gz`) | Status | Backing script & raw log in `45-spike-src2.tar.gz` |
| --- | --- | --- | --- |
| **Sec. 2 — B0 build metrics** (`2138.2 s` total, `1930.7 s` C++, `305` `.o` units, binary/lib sizes, `build_probe` output) | `metrics_B0.txt`, `build_results.txt`, and `build_B0_finish.log` were absent | **Reproduced from preserved B0 records** | `spike45/metrics_B0.txt`, `spike45/build_results.txt`, `spike45/build_B0.log`, `spike45/build_B0_finish.log`, `spike45/addendum/make_metrics_b0.sh`, `spike45/addendum/make_metrics_b0.log` |
| **Sec. 3 — C1, C2 (offline/online/B1 + Q1.11 bonus), C3 (Rust), C4, C5, C6, C7 (Rust + Python UTC & `America/Los_Angeles`), C8, C9, C10** | Source files present (`checks.rs`, `c4_variant.rs`, `c5_parquet.rs`, `verify_py.py`), no raw stdout/stderr logs | **Reproduced unchanged** | `spike45/addendum/run_raw_c1_c11.sh` → `spike45/addendum/raw-c1-c11.log` |
| **Sec. 3 — C3 Python native `fetchall` column for all 21 cases** (findings table populated all rows) | `verify_py.py::check_c3` natively fetched only **11 of 21** labels (see 8.3) | **Reproduced for all 21 cases (+ `t_nulls`)** | `spike45/addendum/c3_py_all21.py` → `spike45/addendum/c3_py_all21.log` |
| **Sec. 3 — C11 closed-file `READ_ONLY`, `READ_WRITE` noop/query, 5k `SIGKILL` recovery (Rust × 2 + Python), HTTP `PUT`** | `c11_repeat_bytes.py` present, no raw output log | **Reproduced unchanged** | `spike45/addendum/run_raw_c1_c11.sh` → `spike45/addendum/raw-c1-c11.log` |
| **Sec. 3 — C11 `RW + CHECKPOINT` and `RW + FORCE CHECKPOINT` (`changed=False, diffs=0`)** | No script or log in archive; not reconciled with research 44 (`single_file_block_manager.cpp`) | **Reproduced & reconciled with DuckDB `v2.0.1` C++ source** (see 8.2a) | `spike45/addendum/c11_checkpoint.py` → `spike45/addendum/c11_checkpoint.log` |
| **Sec. 3 — C11 killed-writer recovery with `threads=1, 2, 4` and 200k-row multi-RG killed WAL (`identical_bytes=True`)** | No script or log in archive | **Partially reproduced / qualified** — 5k kill & 200k single-`INSERT` reproduce bit-identical, **but** a genuine 250k multi-batch `.wal` (12.18 MiB, 3 RGs) is **NOT bit-identical** for `threads > 1` (see 8.2b) | `spike45/addendum/c11_killed_threads_and_200k.py` → `spike45/addendum/c11_killed_threads_and_200k.log` |
| **Sec. 3 — C11 rename-before-recovery (`5` diff bytes at `0x3005..0x3007`, `0x3056..0x3065`) & two fresh creations (`24` diff bytes at `0x0..0x7`, `0x7c..0x8b`)** | No script or log in archive | **Reproduced (exact offsets & counts)** (see 8.2c) | `spike45/addendum/c11_rename_and_fresh.py` → `spike45/addendum/c11_rename_and_fresh.log` |
| **Sec. 4 — T1–T4 28 median timing rows** | Backed by `run_timings.py`, `timings.rs`, `c5_parquet.rs`, and `timings_results.json` in first archive | **Already backed** (re-verified all 28 medians match `timings_results.json`) | `spike45/run_timings.py`, `spike45/timings_results.json` |
| **Sec. 4 — Generation-only baseline (`gen-only` 100k/1M × 1k/10k)** | `timings.rs` had `gen-only`, but `run_timings.py` / `timings_results.json` did not run or log it | **Reproduced** (`0.1231 s`–`1.5309 s`, `634k–812k rows/s`) | `spike45/addendum/gen_only.sh` → `spike45/addendum/gen_only.log` |
| **Sec. 4 — T1–T3 JSON payload keys** (`request_id, route, status, latency_ms, tags`) | Contradicted `src/lib.rs` | **Corrected** — actual keys are `request_id, route, region, http_status, detail` (see 8.3) | `spike45/src/lib.rs` (lines 76–93), `spike45/addendum/gen_only.sh` → `spike45/addendum/gen_only.log` |
| **Sec. 4 — T4 `EXPLAIN` ("both use a `Hash Join` on the `IS NOT DISTINCT FROM` slot key")** | No script or log in archive | **Reproduced** (`EXPLAIN` + `EXPLAIN ANALYZE` on batches 10 & 100; see 8.2d) | `spike45/addendum/t4_explain.py` → `spike45/addendum/t4_explain.log` |
| **Sec. 4 & 7 — T4 `MERGE INTO` slowdown cause ("MVCC column update chains" vs "bitmask + append")** | Unmeasured inference; no profiling or storage inspection in archive | **Not reproduced as measured cause** — retracted as unmeasured inference; replaced with `EXPLAIN ANALYZE` operator timings (see 8.3) | `spike45/addendum/t4_explain.py` → `spike45/addendum/t4_explain.log` |

### 8.2 The results of the re-runs

#### 8.2a C11: `READ_WRITE` + `CHECKPOINT` / `FORCE CHECKPOINT` and Reconciliation with Research 44 (`c11_checkpoint.py` / `c11_checkpoint.log`)

Both a Rust B0 closed file (`1,060,864 B`) and a Python `duckdb 2.0.1` closed file (`536,576 B`) were opened `read_only=False` offline and tested under four sequences while inspecting SHA-256, `.wal` existence at every step, and `DatabaseHeader.iteration` at header offsets `0x1008` (`h1`) and `0x2008` (`h2`):

| Sequence on clean closed file (`wal_size = 0`) | Rust B0 file (`1,060,864 B`) | Python 2.0.1 file (`536,576 B`) | `.wal` created? | Header `iteration` (`h1` / `h2`) |
| --- | --- | --- | :---: | --- |
| `CHECKPOINT` | Unchanged (`0` diffs; `68ba4381...`) | Unchanged (`0` diffs; `5f6392be...`) | Never | `h1=1->1, h2=0->0` |
| `FORCE CHECKPOINT` | Unchanged (`0` diffs; `68ba4381...`) | Unchanged (`0` diffs; `5f6392be...`) | Never | `h1=1->1, h2=0->0` |
| `PRAGMA force_checkpoint; CHECKPOINT` | **Changed** (`1,094` diffs; `68ba4381...` → `11d42765...`) | **Changed** (`426` diffs; `5f6392be...` → `c66883c7...`) | Never | `h1=1->3, h2=0->2` |
| `CREATE TABLE _noop(x INT); DROP TABLE _noop; CHECKPOINT` | **Changed** (`1,081` diffs; `68ba4381...` → `ffd6ded1...`) | **Changed** (`417` diffs; `5f6392be...` → `8013ed2c...`) | Yes (`177→237 B`), removed on `CHECKPOINT` | `h1=1->1, h2=0->2` |

**Reconciling with Research 44 (`single_file_block_manager.cpp`):**
Both observations are true in DuckDB `v2.0.1` (verified in the bundled source inside `/opt/cargo/registry/src/.../libduckdb-sys-1.20001.0/duckdb.tar.gz`):

1. **Research 44 is right about `WriteHeader`:** Whenever a checkpoint actually writes, `SingleFileBlockManager::WriteHeader` (`duckdb/src/storage/single_file_block_manager.cpp:1350`) executes `header.iteration = ++iteration_count` and alternates between header slots `0x1000` and `0x2000`. That is exactly what happened in our third and fourth rows above (`h2=0->2`, and `h1=1->3` on close when `PRAGMA force_checkpoint` remained active).
2. **Why SQL `CHECKPOINT` and `FORCE CHECKPOINT` left a clean closed file unchanged:**
   - In `duckdb/src/function/table/checkpoint.cpp:57-76` and `duckdb/src/transaction/duck_transaction_manager.cpp:250-256`, both SQL `CHECKPOINT` and SQL `FORCE CHECKPOINT` pass default `CheckpointOptions` whose `action` is `CheckpointAction::CHECKPOINT_IF_REQUIRED` (`duckdb/src/include/duckdb/storage/checkpoint/checkpoint_options.hpp:20`). The SQL `FORCE` keyword does not set `ALWAYS_CHECKPOINT`. As review read `duck_transaction_manager.cpp` (lines 240 to 254), `FORCE` keeps new transactions from starting and waits for the exclusive checkpoint lock until the active ones finish; it aborts none. Whether the checkpoint is a `CheckpointType::CONCURRENT_CHECKPOINT` depends on the last commit and the lowest visibility bound, for `CHECKPOINT` and `FORCE CHECKPOINT` alike, not on `FORCE`.
   - In `duckdb/src/storage/storage_manager.cpp:903-905`, `SingleFileStorageManager::CreateCheckpoint` gates the checkpoint on:
     `bool should_checkpoint = wal_size > 0 || config.options.force_checkpoint || options.action == CheckpointAction::ALWAYS_CHECKPOINT;`
   - On a clean closed file (`wal_size == 0`) with default config (`config.options.force_checkpoint == false`), `should_checkpoint` is `false`, so both SQL `CHECKPOINT` and SQL `FORCE CHECKPOINT` return early without calling `WriteHeader` and without creating a `.wal`.
   - Setting `PRAGMA force_checkpoint` (`duckdb/src/function/pragma/pragma_functions.cpp:79-82`) flips `config.options.force_checkpoint = true`, which bypasses the `wal_size > 0` check, executes `WriteHeader` on `CHECKPOINT` (`iteration 1→2`) and again on `close()` (`iteration 2→3`), and changes the SHA-256. Any committed WAL-producing write (`wal_size > 0`) followed by `CHECKPOINT` likewise writes a `.wal`, checkpoints it away, increments `iteration` (`h2: 0→2`), and changes the SHA-256.

#### 8.2b C11: Killed-Writer Recoveries with Explicit `threads=1, 2, 4` and Multi-Row-Group WALs (`c11_killed_threads_and_200k.py` / `c11_killed_threads_and_200k.log`)

Three killed-writer scenarios were tested with explicit `threads=1`, `2`, and `4` (verified via `SELECT current_setting('threads')`):

1. **Part A — Rust B0 5k-row mid-batch `SIGKILL` (`main=12,288 B`, `wal=269,909 B`, 1 row group):**
   - `threads=1`, `2`, `4` all recovered `5,000` rows, `size=798,720 B`, `wal_left=False`, **bit-identical** (`sha256=8f5b5e9796dd6c1418b0648d982494c85215217ff54880f3dc7f76b637acc85b`).
2. **Part B — 200k-row single `INSERT` killed (`checkpoint_threshold='256MB'`, `main=2,371,584 B`, `wal=1,390 B`, 2 row groups):**
   - `threads=1`, `2`, `4` all recovered `200,000` rows across `2` row groups, `size=2,633,728 B`, **bit-identical** (`sha256=1964d31f04458433522e35f9fcb7664adc07a31b19de1abc9a717eb23dd77972`).
   - **Important methodological caveat:** Because a single 200k-row `INSERT` triggers DuckDB's optimistic row-group write directly into `main` (`2,371,584 B`), almost nothing sat in `.wal` (`1,390 B`). That is why the earlier findings' 200k probe appeared bit-identical across thread counts.
3. **Part C — 250k-row multi-batch LARGE WAL (`250 × 1,000`-row inserts with `checkpoint_threshold='256MB'` and `auto_checkpoint_skip_wal_threshold=100000000`, `main=12,288 B`, `wal=12,181,499 B`, 3 row groups genuinely inside `.wal`, 2 independent trials per thread count):**
   - All 6 recoveries produced `250,000` rows, `3` row groups, `size=3,158,016 B`, `wal_left=False`, **but bytes diverged whenever `threads > 1`:**
     - `threads=1` trial 1 vs trial 2: **bit-identical** (`f50b535bf1937403...`, `0` differing bytes).
     - `threads=2` trial 1 (`24fb0479504740a9...`) vs trial 2 (`04c8f6b49ceffda9...`): **NOT bit-identical (`1,550,198` differing bytes)**.
     - `threads=4` trial 1 (`34e7df02280c6558...`) vs trial 2 (`813fb1f8c7448488...`): **NOT bit-identical (`2,240,714` differing bytes)**.
     - `threads=1` vs `threads=2` (trial 1): `2,553,298` differing bytes; `threads=1` vs `threads=4` (trial 1): `2,742,410` differing bytes.

**Correction to section 3 (C11) and section 7 (item 5):** Multi-row-group killed-WAL recovery is **NOT** bit-deterministic across `threads=1, 2, 4` — nor even across two runs at the same `threads=2` or `threads=4` — when multiple row groups are actually replayed and checkpointed out of `.wal`. It was bit-identical only at `threads=1` (or for single-row-group / already-optimistically-written WALs). For Transect's repeat-bytes invariant, a sweeper that recovers a crashed file **once** to a closed file and then retries that closed file still sends identical bytes on every retry; independent multi-threaded recoveries of copies of the same `.wal` may **not** match: in two trials at each thread count, a large log's recoveries matched only with `threads=1`.

#### 8.2c C11: Rename-Before-Recovery & Two-Fresh-Creations Probes (`c11_rename_and_fresh.py` / `c11_rename_and_fresh.log`)

Reproduced exact counts and offsets:

- **Same-filename WAL recovery** (`same_rec_1/store.duckdb` vs `same_rec_2/store.duckdb`, `798,720 B`): `0` differing bytes (`sha256=913e9dbe6ab62bd8...`).
- **Renamed BEFORE WAL recovery** (`rep_0.duckdb` vs `rep_1.duckdb`, `798,720 B`): **`5` differing bytes** (`df9e96f3...` vs `3e0fdcd3...`):
  - `0x3005..0x3007` (3 bytes in metadata block checksum: `b033a7` vs `e94c66`)
  - `0x3056` and `0x3065` (2 bytes inside `0x3056..0x3065`: `'0'` vs `'1'` in serialized catalog name `rep_0` vs `rep_1`).
- **Renamed AFTER WAL recovery + `READ_ONLY` open** (`store.duckdb` vs `renamed_after.duckdb`): `0` differing bytes.
- **Two fresh Rust B0 (`c11-make`) creations with SAME filename (`store.duckdb`, `1,060,864 B`):** **`24` differing bytes** (`8472cea3...` vs `1da21d5f...`):
  - `0x0..0x7` (8-byte main header checksum)
  - `0x7c..0x8b` (16-byte random `db_identifier`).
- **Two fresh Python 2.0.1 creations with SAME filename (`store.duckdb`, `536,576 B`):** same **`24` differing bytes** at `0x0..0x7` and `0x7c..0x8b` (`4fb7f3dc...` vs `f6c62170...`).
- **Two fresh Rust B0 creations with DIFFERENT filenames (`fresh_a.duckdb` vs `fresh_b.duckdb`, `1,060,864 B`):** **`38` differing bytes** (`0x0..0x7`, `0x7c..0x8b`, metadata checksum `0x3002..0x3007`, plus 8 catalog-name bytes `'a'`/`'b'` at `0x3073`, `0x3084`, `0x31db`, `0x31ec`, `0x336e`, `0x337f`, `0x3442`, `0x3453`).

#### 8.2d T4: `EXPLAIN` and `EXPLAIN ANALYZE` Plans (`t4_explain.py` / `t4_explain.log`)

Using the exact DDL and SQL statements from `src/bin/timings.rs` (lines 286–386):

- **`EXPLAIN` on empty tables:**
  - `DELETE ... USING`: `Delete` ← `Hash Join (INNER, IS NOT DISTINCT FROM on 4 slot columns + _transect_position < _transect_position)` over sequential scans of `job_state` and `temp.staging`.
  - `INSERT ... NOT EXISTS`: `Insert` ← `Projection` ← `Hash Join (ANTI, IS NOT DISTINCT FROM on 4 slot columns)` over sequential scans of `temp.staging` and `job_state`.
  - `MERGE INTO`: `Merge Into` ← (`Projection` ← `Hash Join (RIGHT on empty, LEFT when populated, IS NOT DISTINCT FROM on 4 slot columns)`, `Update` ← `Merge Action Source (WHEN MATCHED THEN UPDATE)`, `Insert` ← `Projection` ← `Merge Action Source (WHEN NOT MATCHED THEN INSERT)`).
- **`EXPLAIN ANALYZE` on disk-backed 10,000-slot workload (batch size 1,000, 100 batches = 100,000 rows, finishing at 10,000 rows):**
  - `DELETE ... USING` + `INSERT ... NOT EXISTS`:
    - Batch 10/100 (`6,256` target rows): `DELETE` total `0.0062 s`, `INSERT` total `0.0072 s` (`0.0134 s` combined).
    - Batch 100/100 (`10,000` target rows): `DELETE` total `0.0054 s`, `INSERT` total `0.0117 s` (`0.0171 s` combined).
  - `MERGE INTO`:
    - Batch 10/100 (`6,256` target rows; 650 updated, 350 inserted): Total `0.0162 s`, of which `Update` = **`10.0 ms`**, `Hash Join` = `0 µs`, `Insert` = `0 µs`.
    - Batch 100/100 (`10,000` target rows; 1,000 updated, 0 inserted): Total `0.0671 s`, of which `Update` = **`60.0 ms`**, `Hash Join` = `0 µs`, `Insert` = `0 µs`.

#### 8.2e C3: All-21 Python `duckdb 2.0.1` Native Readback (`c3_py_all21.py` / `c3_py_all21.log`)

Fetched all 21 rows from `/tmp/spike45_out/c3.duckdb` natively (`SELECT id, label, raw_s, variant_typeof(v), (v IS NULL), v::JSON::VARCHAR, v::VARCHAR, v`) plus `t_nulls`:

- All 11 previously fetched labels matched as before (`nested_obj_arr` `dict`, `unsorted_keys` `dict`, `null_in_array` `[1, None, 3]`, `neg_zero` `float(-0.0)` with `copysign=-1.0`, `one_point_zero` `float(1.0)`, `one_int` `int(1)`, `i64_min` exact `int`, `i64_max` exact `int`, `nul_scalar_str` `'a\x00b'` `contains_nul=True len=3`, `non_ascii_str` `'héllo 🌍 日本語'`, `duplicate_key` `{'a': 2}`).
- All 10 previously omitted labels are now natively verified:
  - `scalar_int` → `int(42)`, `scalar_float` → `float(3.14)`, `scalar_string` → `str('hello')`, `scalar_true` → `bool(True)`
  - `empty_object` → `dict({})`, `empty_array` → `list([])`
  - `top_level_null` → `NoneType(None)` (`is_null=True`, `v::JSON=None`, matching `t_nulls` where both `json_null` and `sql_null` return `VARIANT_NULL`, `is_null=True`, `None`)
  - `nul_and_non_ascii_obj` → `dict({'nul': 'a\x00b', 'utf8': 'héllo 🌍 日本語'})` (`nul_key_contains_nul=True`, `utf8_ok=True`)
  - `deep_128_obj` → 128-nested `dict` (`depth=128`, `leaf=1`, `json_len=769`)
  - `deep_128_arr` → 128-nested `list` (`depth=128`, `leaf=1`, `json_len=257`).

#### 8.2f Item 2 (`metrics_B0.txt`) and Item 3 (`raw-c1-c11.log`)

- **`~/spike45/metrics_B0.txt`:** Generated from the still-intact B0 build artifacts (`build_results.txt` mtime `1796963052.32`, `target-b0/release/build/libduckdb-sys/db108d659a8bef1b/run/invoked.timestamp` mtime `1796963248.52`, `libduckdb.a` mtime `1796965179.16` / `153,976,854 B`, `liblibduckdb_sys-da55662989c39252.rlib` mtime `1796965179.64` / `154,754,950 B`, `target-b0/release/build_probe` `76,323,752 B` unstripped / `61,140,616 B` stripped, `305` `.o` files, and `build_B0_finish.log` `10.90 s`), matching the exact schema of `metrics_B1.txt` and `metrics_B2.txt` (`elapsed_sec=2138.22`, `libduckdb_cpp_sec=1930.65`). Provenance logged in `addendum/make_metrics_b0.log`.
- **`~/spike45/addendum/raw-c1-c11.log`:** Captured from an unchanged re-run of `build_probe` (B0, B1, B2), `target-b0/release/checks all-b0`, `target-b0/release/checks c2-online`, `target-b0/release/c4_variant`, `target-b1/release/checks all-b1`, `target-b2/release/c5_parquet c5`, `verify_py.py`, `TZ=America/Los_Angeles verify_py.py c7`, and `c11_repeat_bytes.py` via `addendum/run_raw_c1_c11.sh` (exit code `0`).

### 8.3 Three corrections to this file as first written, checked against the code

1. **T1–T3 JSON payload keys (`src/lib.rs`, `format_json_payload`, lines 76–93):**
   - this file as first written (line 292) stated the 5 keys of the ~184-byte JSON payload were `request_id`, `route`, `status`, `latency_ms`, `tags`.
   - **Actual code in `src/lib.rs` (lines 86–92) and verified output in `addendum/gen_only.log`:** The 5 keys are **`request_id`**, **`route`**, **`region`**, **`http_status`**, and **`detail`** (e.g. `{"request_id":"req-0000000001","route":"/api/v1/workspaces/org-001/items/00001","region":"us-east-1","http_status":200,"detail":"worker-span-ms-1.62-attempt-2-tag-prod-cluster-alpha"}`, `183–185` bytes, `sample_payload_bytes=184`).

2. **Which C3 cases Python natively read back in `verify_py.py` (`verify_py.py::check_c3`, lines 54–69):**
   - this file as first written (Section 3, C3 table, lines 100–113) filled the `Python native (fetchall)` column for all 21 cases as if `verify_py.py` had natively fetched them all.
   - **Actual code in `verify_py.py::check_c3`:** Lines 54–56 queried SQL columns (`variant_typeof(v)`, `v::JSON::VARCHAR`, `v::VARCHAR`, `v IS NULL`) for all 21 rows, **but** lines 63–65 (`SELECT label, v FROM t WHERE label IN (...)`) natively fetched only **11 of the 21 labels** (`nested_obj_arr`, `unsorted_keys`, `null_in_array`, `neg_zero`, `one_point_zero`, `one_int`, `i64_min`, `i64_max`, `nul_scalar_str`, `non_ascii_str`, `duplicate_key`), omitting the other **10** (`scalar_int`, `scalar_float`, `scalar_string`, `scalar_true`, `empty_object`, `empty_array`, `top_level_null`, `nul_and_non_ascii_obj`, `deep_128_obj`, `deep_128_arr`). All 21 cases (+ `t_nulls`) have now been natively fetched and verified in `addendum/c3_py_all21.py` / `addendum/c3_py_all21.log`, and every one matches the reported Python types and values.

3. **Cause of the T4 `MERGE INTO` slowdown (this file as first written, lines 334 and 461):**
   - this file as first written stated that `MERGE INTO` degraded super-linearly *"because repeated in-place `UPDATE`s on the same 10,000 rowids accumulate DuckDB MVCC column update chains, whereas `DELETE+INSERT` marks deleted rowids in a bitmask and appends new vectors cleanly."*
   - **Correction:** That internal storage explanation was an **unmeasured inference**, not a measured fact — the first spike measured only end-to-end wall-clock times and did not profile `MERGE INTO` or inspect DuckDB's column update segments.
   - **What is now actually measured (`addendum/t4_explain.log`):** `EXPLAIN` confirms both patterns plan a `Hash Join` on the `IS NOT DISTINCT FROM` slot keys, and `EXPLAIN ANALYZE` on the 10k-slot workload measures that `MERGE INTO`'s growing per-batch latency sits inside its **`Update` operator** (`10.0 ms` at batch 10/100 → `60.0 ms` at batch 100/100, while `Hash Join` remains `0 µs`), whereas `DELETE ... USING` (`5.4–6.2 ms`) and `INSERT ... NOT EXISTS` (`7.2–11.7 ms`) remain roughly flat. What happens *inside* DuckDB's `Update` operator to cause that growth remains unmeasured by this spike.
