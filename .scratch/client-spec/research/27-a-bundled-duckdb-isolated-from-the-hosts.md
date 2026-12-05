# Research: a bundled DuckDB isolated from the host's

- **Ticket:** `issues/27-research-a-bundled-duckdb-isolated-from-the-hosts.md`. Everything in this file is conditional ("if DuckDB were used"): DuckDB is a leaning recorded under "Leanings, not decisions" in `CONTEXT.md`, not a decision. This file reports findings only. It recommends no storage engine, no way of linking, and no packaging choice; it edits no specification and adds no code or dependency.
- **Sources read:** on 2026-12-04 and 2026-12-05 (UTC), from the survey manifests (2026-12-03 and 2026-12-04 in the researcher's local time, UTC-8). Every date below is UTC.
- **Web research:** authorised by the maintainer on 2026-12-03 for this ticket, for the agent working it, for its survey subagents, and for its reviewers. All web access was read-only (`curl` with generic user agent `research-client/1.0`, and `gh api` GET): nothing was posted, filed, or sent, and no name, email address, or project name was included in any request.
- **Network recipes:** the maintainer allowed `just sync`, `just install-allium`, and `just install-tools` if the baseline gate needed them. On the fresh worktree, all three ran (`just sync` for the missing pixi environment providing `bg-project-check`, `just install-allium` for the pinned Allium checker, and `just install-tools` for `cargo-fuzz`), after which `just check` ended `All checks passed and the worktree is unchanged.`
- **State of this file:** complete for hand-back (revised through Key Moment 1 Rounds 1–2 and Key Moment 2 Rounds 1–2; includes findings, Fit on all 22 comparables, wish-mapping for the four meanings of "single statically linked binary", bearings on open questions 6 and 15, "Free-threaded wheels", and any hypothetical storage-engine question, and Follow-ups 1–19).

## How the sources were checked

- **Survey.** Six research subagents surveyed one area each: `duckdb-rs` (`libduckdb-sys` and `duckdb`) and Cargo rules (Group A); DuckDB core and documentation (Group B); the `duckdb` Python client and PyPI wheels (Group C); ELF/Mach-O dynamic loaders, linker visibility, Rust `cdylib`/`bin` linking, wheel tooling, `abi3`, and free-threaded Python (Group D); Python comparables (Group E); and Rust `-sys` crates, SQLite's two-copy documentation, and DuckDB-embedding packages (Group F). Every source was fetched read-only and saved locally with its URL, pin, and UTC fetch timestamp recorded in a per-group `manifest.tsv`.
- **No builds or measurements.** Nothing was built, no wheel or crate archive was downloaded to unpack or inspect (`nm`, `otool`, `readelf`), and nothing was measured. Every claim that only a build, binary inspection, or runtime measurement can settle is recorded under "Follow-ups" with what would be built or measured and on which of the six targets or data.
- **Fixed pins for DuckDB.** Every DuckDB source uses these pins (established 2026-12-04 UTC):

| What | Pin | Commit |
| --- | --- | --- |
| `duckdb/duckdb` | `v2.0.1` (released 2026-11-20) | `8d78114e90a53823803660bf821f6073ac87da8c` |
| `duckdb/duckdb-web`, `docs/2.0/` | commit | `abe8ff78d5d4f9f26c48188f4ad0c62dec08b569` |
| `duckdb/duckdb-python` | `v2.0.1` | `de8eed775826e6c515af3656a6a88e00559a903b` |
| `duckdb/duckdb-rs` (`duckdb`, `libduckdb-sys`) | `v1.20001.0` | `e3b2d244c90e9074db5e4af635bad58ab469b672` |
| PyPI `duckdb` | `2.0.1` (`https://pypi.org/pypi/duckdb/2.0.1/json`, registry JSON, unpinnable, read 2026-12-04 UTC) | — |

  **Stated:** `crates/libduckdb-sys/.duckdb-release` at `v1.20001.0` names `DUCKDB_RELEASE_COMMIT=8d78114e90a53823803660bf821f6073ac87da8c` (`v2.0.1`), so the crate pin and Python package pin name the same DuckDB release as stated by the pin file (nobody unpacked `duckdb.tar.gz`). At `duckdb/duckdb-web` `abe8ff7`, `_data/versions.csv` marks `2.0` as `current` (`LTS`), `_config.yml` sets `latest_duckdb_version: "2.0.1"`, and `docs/2.0/index.md` carries `redirect_from` entries for `/docs/stable/index`, `/docs/current/index`, `/docs/lts/index`, and `/docs/preview/index`, confirming `docs/2.0/` is the stable documentation set at that commit. Post-pin changes on `duckdb/duckdb-rs` `main` (PR #968 at `068fca8`, merged 2026-11-26) are noted separately and explicitly labelled as post-pin.
- **Other projects and unpinnable pages.** Every other project is pinned to its latest release tag or commit at fetch time (2026-12-04 or 2026-12-05 UTC). Issue, PR, and commit threads have no version and are cited by URL (and comment id where one comment is quoted), with the speaker's login and role (`author_association` or the project's own record). Unpinnable pages (musl wiki, `sqlite.org/*.html`, `psycopg.org` release article, registry JSON endpoints) are marked "unpinnable" with their UTC read date. Earlier research (`research/17-platform-facts.md`, P10 and P11, which read `duckdb-web` at `c53d1db`) was read for leads only; every source cited here was fetched independently.
- **Epistemic labels.** Every claim on linking, symbols, or two copies carries one label: **Stated** (a named primary source says it, quoted), **Inferred** (two or more stated facts composed into a consequence, never a verdict word in our own voice), **Unverified** (met in a lead or user report with no primary confirmation), or **Follow-up N** (only a build, binary inspection, or measurement can settle it). Registry metadata (PyPI, crates.io, GitHub Releases asset lists) appears in tables, never in blockquotes, labelled as that package's own registry metadata.
- **Machine check.** Every `Source: <key>` line is followed directly, with no blank line, by one Markdown blockquote checked by `check_quotes.py` as a verbatim substring of the saved file recorded in the manifests (including repository files at `bf6deef`, registered under backticked paths). A suffix `(line breaks collapsed)` marks a quotation that matches once line breaks and indentation are collapsed, with verbatim wording.

## The note, its two wishes, and repository facts

The maintainer's note of 2026-12-02, quoted verbatim in the ticket (repository file at `bf6deef`):

Source: `.scratch/client-spec/issues/27-research-a-bundled-duckdb-isolated-from-the-hosts.md`
> "We want use rust in part so that (if we use DuckDB) we can compile a single statically linked binary. Ideally this should allow us to have a version of DuckDB that is different from the host (e.g. a Python user might be using DuckDB for other purposes, we do not want to affect what version they use / depend on.)."

The note states two distinct wishes, both conditional on "if we use DuckDB":

1. **Wish 1 (packaging/distribution):** compiling "a single statically linked binary".
2. **Wish 2 (version independence from the host):** carrying a version of DuckDB that differs from the host's without affecting what version the host uses or depends on — across both audiences named in decision 0003: a Python host that has imported the `duckdb` Python package, and a Rust host whose own dependencies include DuckDB.

Repository facts verified at `bf6deef`:

- **Storage engine is a leaning, not a decision.** `rough_ideas.md` line 64 lists "the local table format (DuckDB files or another columnar format)" under "Not yet discussed". `CONTEXT.md` records DuckDB under "Leanings, not decisions". Neither `docs/specs/transect-client.allium` nor `docs/project/open-decisions.md` names DuckDB, a storage engine, or how an engine is linked.
- **Specification exclusions and nearest open questions.** `docs/specs/transect-client.allium` lines 42–43 exclude the on-disk format:

Source: `docs/specs/transect-client.allium`
> --   The on-disk form of the local databases, which is private
> --   to the client. How a snapshot state table is captured (open questions 4

  Open question 6 (line 1495) asks what establish does with local databases a previous run left in the same location. Open question 15 (line 1500) asks in what form the hand-over is carried, with push to the collector settled on 2026-12-01 (superseding the earlier pull leaning noted in `research/17-platform-facts.md`).
- **Crate direction, dependency policy, targets, and free-threaded wheels.** Decision 0003 (`docs/decisions/0003-crate-layering.md`) fixes `transectpy` -> `transect` -> `libtransect`, with PyO3 only in `crates/transectpy` (`crate-type = ["cdylib"]`). Decision 0005 requires caret ranges, committed lockfiles, offline `--locked` gates, and a decision note for any new dependency (and `deny.toml` bans `openssl-sys`). Decision 0007 (`docs/decisions/0007-supported-platforms.md`) names six intended shipping targets — glibc and musl Linux on `x86_64` and `aarch64`, and macOS on `x86_64` and `arm64` — with `abi3` wheels and a Python 3.11 floor, and two gated platforms (`ubuntu-latest` x86_64 and `macos-latest` arm64). `docs/project/open-decisions.md` lines 34–36 list "Free-threaded wheels": whether the release workflow also builds `cp314t` wheels for free-threaded Python, which it currently describes as "which the stable ABI does not cover".

---

## 1. Linking

If DuckDB were used, three primary upstream codebases govern how it is built and linked: DuckDB core (`duckdb/duckdb` `v2.0.1`), the Rust binding (`duckdb/duckdb-rs` `v1.20001.0`), and the Python client (`duckdb/duckdb-python` `v2.0.1`) that a Python host may have imported.

### 1.1 DuckDB core (`duckdb/duckdb` `v2.0.1`, `duckdb/duckdb-web` `abe8ff7`)

**Stated:** `src/CMakeLists.txt` builds both a static archive (`duckdb_static`) and a shared library (`duckdb`) from the core object files and eleven vendored third-party object libraries (plus `duckdb_jemalloc` when enabled):

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/src/CMakeLists.txt
> add_library(duckdb_static STATIC ${ALL_OBJECT_FILES} ${LINK_OBJECTS})
> target_link_libraries(duckdb_static PUBLIC ${DUCKDB_SYSTEM_LIBS})
> link_threads(duckdb_static PUBLIC)

**Stated:** Starting in DuckDB 2.0 (PR `duckdb#25814` and `duckdb#26188`), static extension linking moved from compile time to link time. The old `bundle-library` target (`libduckdb_bundle.a`) and automatic extension registration inside `libduckdb_static.a` were removed. Extensions (`lib<name>_extension.a`), `libduckdb_httplib.a`, and dynamic extension loading (`libduckdb_loadable_extensions.a`) are now separate static archives that must appear before `libduckdb_static.a` on single-pass linkers and be registered via `duckdb_register_static_extension()` (or a generated `duckdb_register_static_extensions()`).

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/dev/building/linking_extensions.md
> * The `bundle-library` Makefile target that merged everything into a single `libduckdb_bundle.a`. Extensions, `httplib`, and loadable extensions are now separate archives.
> * The generated loader that `libduckdb_static.a` used to register extensions automatically. `libduckdb_static.a` no longer registers extensions on its own.

**Stated why (link-time extension archives):** In PR `duckdb#25814`, `carlopi` (`MEMBER`) stated:

Source: https://github.com/duckdb/duckdb/pull/25814
> This is a problem at two main layers: CI and developer iteration speed, since recompile times and ccache utilisation suffer. Possibly also relevant: binaries compiled with knowledge of the configuration mean that what is tested and what is deployed can ship different logic.

**Stated (amalgamation removed in DuckDB 2.0):** The single-file `duckdb.cpp`/`duckdb.hpp` amalgamation build was deprecated and removed in DuckDB 2.0 (PR `duckdb#22217`, merged 2026-04-22). The `v2.0.1` release asset `libduckdb-src.zip` (185,183 bytes) contains only the four C headers (`duckdb.h`, `duckdb_v2.h`, `duckdb_extension.h`, `duckdb_extension_v2.h`).

Source: https://github.com/duckdb/duckdb/pull/22217
> The amalgamation has grown too large to be compiled reasonably. This PR removes it.

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/.github/workflows/Main.yml
>           zip -j libduckdb-src.zip \
>             src/include/duckdb.h \
>             src/include/duckdb_v2.h \
>             src/include/duckdb_extension.h \
>             src/include/duckdb_extension_v2.h

**Stated (prebuilt `v2.0.1` release archives):** At `v2.0.1`, DuckDB publishes both `duckdb-shared-libs-*.tar.gz` and `duckdb-static-libs-*.tar.gz` for glibc Linux (`amd64`, `arm64`), musl Linux (`amd64`, `arm64`), macOS (`amd64`, `arm64`, plus a universal shared library but no universal static archive), and Windows (sizes in Section 5). On musl, `CMakeLists.txt` defines `-D__MUSL_ENABLED__` and `-Wl,-z,stack-size=8388608`. Official glibc Linux binaries require glibc 2.28+ (`manylinux_2_28`, since DuckDB 1.3.0); macOS binaries require macOS 12+, with `osx_amd64` marked deprecated in 2.0 and scheduled to be dropped in 2.1.

### 1.2 Rust binding (`duckdb/duckdb-rs` `v1.20001.0`, `libduckdb-sys`)

**Stated:** `crates/libduckdb-sys/build.rs` dispatches among four linking modes:

Source: https://raw.githubusercontent.com/duckdb/duckdb-rs/v1.20001.0/crates/libduckdb-sys/build.rs
>     #[cfg(feature = "bundled")]
>     build_bundled_backend::main(&out_dir);
>     #[cfg(not(feature = "bundled"))]
>     build_linked::main(&out_dir)

1. **Default linked mode (`download-lib`):** `libduckdb-sys`'s `default = ["capi-v1", "vcpkg", "pkg-config", "download-lib"]` downloads a prebuilt `duckdb-shared-libs-*.tar.gz` at build time (unless `DUCKDB_LIB_DIR` or `DUCKDB_DOWNLOAD_LIB=0` is set, or `loadable-extension` is active) and emits `cargo:rustc-link-lib=dylib=duckdb`, copying the shared library into `OUT_DIR` for Cargo's loader path. At `v1.20001.0`, `LibduckdbArchive::for_target` covers glibc Linux (`x86_64`, `aarch64`), macOS (`*-apple-darwin` universal), and Windows MSVC; both musl targets return `None` and fail the build. **Stated (post-pin, `main` at `068fca8`, PR #968, merged 2026-11-26):** `duckdb-rs` added musl archives (`duckdb-shared-libs-linux-{amd64,arm64}-musl.tar.gz`) to `download-lib` along with a check that rejects `download-lib` on Linux targets using `+crt-static`.
   - **Stated why (`download-lib` as default):** `mlafeldt` (`MEMBER`) in PR `duckdb-rs#628` (and `Maxxen`, `MEMBER`, in `duckdb-rs#841`):

Source: https://github.com/duckdb/duckdb-rs/pull/628
> This will make building much easier - no toolchain to compile DuckDB, or manual downloads and fiddling with `DUCKDB_LIB_DIR`, etc.

Source: https://github.com/duckdb/duckdb-rs/issues/841#issuecomment-5522648292
> The plan is to default to dynamic linking, either by downloading a prebuilt binary from us at build-time or having one provided by the user. For extensions we will likely do the same "vtable" trick we do with the current experimental C-API/rust extensions, which does allow you to avoid actually linking against libduckdb. Maybe we could do something similar for client libraries too.

2. **`bundled` (`cc` backend, static DuckDB; C++ runtime named without a link kind):** Unpacks `crates/libduckdb-sys/duckdb.tar.gz` — which is packaged by DuckDB's `scripts/package_build.py` into per-directory unity files (`ub_<dir>.cpp`) plus individual non-unity sources listed in `duckdb/manifest.json`, not a single amalgamated file — and compiles them with `cc::Build` (`-std=c++17`, `-w`, `DUCKDB_EXTENSION_AUTOINSTALL_DEFAULT=1`, `DUCKDB_EXTENSION_AUTOLOAD_DEFAULT=1`). It emits `cargo:rustc-link-lib=static=duckdb`, `cargo:rustc-link-lib=static:+whole-archive=duckdb_static_extension_autoregister`, and (via `cc-rs` `cc-v1.12.0` default `.cpp(true)` without `.cpp_link_stdlib_static(true)`) names the C++ standard library (`c++` on Apple targets and Clang using `libc++`, otherwise `stdc++`) to `rustc` with no link kind, unless `CXXSTDLIB_STATIC` makes it static. **Inferred:** under the `rustc` rule below this is a dynamic link except when building a static executable; the result per target is **Follow-ups 1, 6, 7**:

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/src/doc/rustc/src/command-line-arguments.md (line breaks collapsed)
> If the kind is not specified in the `link` attribute or on the command-line, it will link a dynamic library by default, except when building a static executable.

   It compiles `core_functions` plus optional `parquet`, `json`, and `bundled-icu`. It passes **no** `-fvisibility=hidden`, no symbol prefix, and no C++ namespace override (only the generated `duckdb_register_static_extensions` wrapper carries `__attribute__((visibility("hidden")))`). At `v1.20001.0`, `scripts/upgrade.py` excludes `third_party/jemalloc` (`# The cc backend cannot compile jemalloc's C sources as C++.`); **post-pin** in PR #968 (`068fca8`, 2026-11-26), `okruitho` (`MEMBER`) added a C pass for jemalloc on 64-bit non-musl Linux unless `DUCKDB_DISABLE_JEMALLOC` is set. **No stated rationale found** in `libduckdb-sys` or `duckdb-rs` issues/PRs for omitting visibility flags or symbol prefixes in `build_bundled_cc.rs` (checked `build.rs`, `build_bundled_cc.rs`, `README.md`, and 28 issue/PR searches).
   - **Stated (`libduckdb-sys` on `bundled` vs `download-lib`):** In `crates/libduckdb-sys/Cargo.toml`, `download-lib` pulls `ureq`/`rustls` into build-dependencies unless `default-features = false` is set.
3. **`bundled-cmake` (experimental upstream CMake backend):** Introduced in PR `duckdb-rs#732` (`mlafeldt`, `MEMBER`: "Reusing that upstream mechanism is much more maintainable than inventing a parallel extension build/link system in Rust. *Let DuckDB build DuckDB.*"). Links static archives (`duckdb_static_extension_autoregister` with `static:+whole-archive=`, `duckdb_static_extension_loader`, optional `duckdb_httplib`/`duckdb_loadable_extensions`, extension archives, `duckdb_static`) plus dynamic system libraries (`dl`, `pthread`, `stdc++` on Linux `gnu`; `c++` on macOS). Two constraints at `v1.20001.0`: `Cargo.toml` sets `exclude = ["duckdb-sources"]`, so `bundled-cmake` panics on crates.io packages outside a git checkout; and `build_bundled_cmake.rs` panics on non-`gnu` Linux (`bundled-cmake on linux is currently only supported with the 'gnu' target env (libstdc++); got '{target_env}'`), rejecting musl. Unlike `bundled`, `bundled-cmake` lets callers disable dynamic extension loading via `DUCKDB_DISABLE_EXTENSION_LOAD=1`.
4. **System or user-supplied library (`DUCKDB_LIB_DIR`, `vcpkg`, `pkg-config`, bare fallback) and `DUCKDB_STATIC`:** Emits `dylib=duckdb` by default, or `static=duckdb_static` if `DUCKDB_STATIC` is set to a non-`"0"` value (PR #655). Unlike `bundled`, `build_linked.rs` emits no C++ standard library link directive under `DUCKDB_STATIC`; a user in `duckdb-rs#156` (`Dimirolz`, `NONE`) reported needing `RUSTFLAGS="-C link-arg=-lstdc++"`.

### 1.3 DuckDB Python client (`duckdb/duckdb-python` `v2.0.1`)

**Stated:** This is the other party when a Python host imports `duckdb`. `duckdb-python` `v2.0.1` builds via `scikit-build-core>=0.11.4` and `nanobind>=3.0` (not `pybind11`), vendoring DuckDB as a git submodule (`external/duckdb`), compiling `duckdb_static` with `INTERFACE_POSITION_INDEPENDENT_CODE ON`, and statically linking `duckdb_static`, `nanobind-static` (or `nanobind-static-abi3`), `duckdb_httplib`, `duckdb_loadable_extensions`, and four extensions (`core_functions`, `json`, `parquet`, `icu`) into one Python extension module (`_duckdb`) rather than shipping a separate `libduckdb` shared library in the wheel (as the build files configure it; no released wheel was inspected, **Follow-up 1**).

Source: https://raw.githubusercontent.com/duckdb/duckdb-python/de8eed775826e6c515af3656a6a88e00559a903b/cmake/duckdb_loader.cmake
>   # Link to the DuckDB static library
>   target_link_libraries(${target_name} INTERFACE duckdb_static)
> 
>   # Enable position independent code for shared library builds
>   set_target_properties(${target_name}
>                         PROPERTIES INTERFACE_POSITION_INDEPENDENT_CODE ON)

Source: https://raw.githubusercontent.com/duckdb/duckdb-python/de8eed775826e6c515af3656a6a88e00559a903b/CMakeLists.txt
> nanobind_add_module(
>   _duckdb
>   NB_STATIC
>   ${DUCKDB_PY_STABLE_ABI}

**Stated:** Linux CI wheels compile with `clang`/`clang++`, `lld`, and ThinLTO inside `manylinux_2_28` (stated rationale in `duckdb-python#703`, `evertlammerts`, `MEMBER`: matching DuckDB's Linux CLI/library codegen) and run `auditwheel repair`; macOS wheels build with `MACOSX_DEPLOYMENT_TARGET = "10.15"` (stated rationale in `pyproject.toml`: `nanobind` C++17 aligned new/delete). Neither `duckdb-python` nor `duckdb` passes `-static-libstdc++` on `manylinux` (`nanobind_musl_static_libcpp` activates only when `AUDITWHEEL_PLAT` matches `musllinux`, and `duckdb` publishes no `musllinux` wheels). **No stated rationale found** in `duckdb-python` build files, docs, or searched issues for statically linking `duckdb_static` into `_duckdb` instead of shipping a separate shared library. **Inferred:** Linux `manylinux_2_28` `_duckdb` wheels dynamically link the system `libstdc++` (or a grafted copy if `auditwheel` bundles one; **Follow-up 1**), and macOS wheels link Apple's `libc++.1.dylib`.

---

## 2. Two copies in one process

This section separates the two host audiences decision 0003 defines: a Python host that has imported the `duckdb` Python package, and a Rust host whose own dependencies include DuckDB (or that embeds/loads another copy). Every composition of stated rules is labelled **Inferred**, and what only a build or run can confirm is labelled **Follow-up N**.

### 2.1 Python host (host imports `duckdb`; client ships a PyO3 `cdylib` wheel)

#### Symbols per platform

Four sets of stated facts interact here: what DuckDB core marks visible, what `duckdb`'s `_duckdb` module exports, what `rustc` exports from a `cdylib` (such as `transectpy._transectpy`), and how each platform's loader resolves symbols.

1. **DuckDB core export macros and namespaces (`Stated`):** On Linux and macOS GCC/Clang, `DUCKDB_API` expands to empty (`winapi.hpp`), while `DUCKDB_C_API` unconditionally expands to `__attribute__((visibility("default")))` unless overridden by `-DDUCKDB_C_API=` (`src/include/duckdb.h`). Top-level `CMakeLists.txt` sets no global `-fvisibility=hidden` or version script on `duckdb` or `duckdb_static`. All core C++ code sits in `namespace duckdb`, and `src/include/duckdb.h` provides no option to prefix or rename C API symbols (`duckdb_*`). DuckDB renames several of its vendored third-party libraries (those listed here; not every `third_party/` directory was checked) into `duckdb_`-prefixed namespaces or prefixes (`duckdb_fmt`, `duckdb_re2`, `duckdb_zstd`, `duckdb_mbedtls`, `duckdb_miniz`, `duckdb_yyjson`, `duckdb_hll` for `hyperloglog`, and `duckdb_je_` with `--without-export` for jemalloc, while `utf8proc` sits inside `namespace duckdb`) — stated rationale from co-creator Hannes Mühleisen (`hannes`, `MEMBER`, commits `5449d816f564` and `263c845aea4c`): `"rename fmt:: to duckdb_fmt:: to avoid namespace clashes with other fmt"` and `"renamed re2 to duckdb_re2 to avoid conflicts with other versions"`. In addition, `third_party/re2`, `third_party/mbedtls`, and `third_party/fsst` set hidden visibility in CMake (`set(CMAKE_CXX_VISIBILITY_PRESET hidden)`). **Inferred:** `bundled`'s `cc` build passes no visibility flag and ignores `third_party/*/CMakeLists.txt`, so it does not apply those CMake presets; and while `duckdb_*` prefixing separates DuckDB from host `fmt`/`re2`/`zstd`/`jemalloc`, two copies of DuckDB share the same `duckdb::`, `duckdb_*`, and `duckdb_je_*` symbol names unless hidden or localized at link/load time.

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/third_party/re2/CMakeLists.txt
> set(CMAKE_CXX_VISIBILITY_PRESET hidden)

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/third_party/fsst/CMakeLists.txt
> set(CMAKE_CXX_VISIBILITY_PRESET hidden)

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/src/include/duckdb.h
> #if defined(__GNUC__) || defined(__clang__)
> #define DUCKDB_C_API __attribute__((visibility("default")))
> #else
> #define DUCKDB_C_API
> #endif

2. **What the host's `_duckdb` extension is configured and intended to export (`Stated`; actual tables: Follow-up 1):** `duckdb-python` `v2.0.1` sets no `-fvisibility=hidden`, `-Bsymbolic`, or export list on `duckdb_static` or its 11 binding object libraries (only `nanobind` itself is hidden via `nanobind_set_visibility`). In `duckdb-python#81` (2025-09-25), `evertlammerts` (`MEMBER`) briefly restricted `_duckdb`'s exports to `duckdb_adbc_init` and `PyInit__duckdb`; after downstream C-API users (`numbduck`, `#404`) broke on macOS, `#445` (merged 2026-05-08, shipped from `v1.5.3` into `v2.0.1`) reverted the restriction:

Source: https://github.com/duckdb/duckdb-python/issues/445
> Fixes #404 and effectively reverts most of #81.
> 
> After this lands we export:
> * All C API symbols
> * The Arrow ADBC entrypoint (`duckdb_adbc_init`)
> * The Python extension entrypoint (`PyInit__duckdb`)
> * Lots of mangled C++ symbols. This gives us better stacktraces again.

   The same wheel also ships `adbc_driver_duckdb`, which locates `_duckdb` via `importlib.util.find_spec("_duckdb")` and loads it with `adbc_driver_manager.AdbcDatabase(driver=driver_path(), entrypoint="duckdb_adbc_init")`. At `v2.0.1`, `duckdb-python` never calls `sys.setdlopenflags` or `RTLD_GLOBAL` (the 2022 `RTLD_GLOBAL` wrapper in `duckdb#3381` was removed in `duckdb#3783`).

3. **What `rustc` exports from a PyO3 `cdylib` (`Stated`):** `crates/transectpy/Cargo.toml` sets `crate-type = ["cdylib"]`. At `rust-1.100.1` (`compiler/rustc_codegen_ssa/src/back/symbol_export.rs`, `linker.rs`, `link.rs`), `rustc` limits `cdylib` exports to `SymbolExportLevel::C` (Rust `#[no_mangle]`/`#[export_name]` items such as `PyInit__transectpy`), emitting a GNU ld version script (`global: <symbols>; local: *;`) on ELF (glibc and musl Linux) and `-exported_symbols_list <file>` on macOS, and appends symbols from a native static archive *only* if `NativeLibKind::Static { export_symbols: Some(true), .. }` is set (which `libduckdb-sys`'s `cc::Build` does not set):

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/compiler/rustc_codegen_ssa/src/back/linker.rs
>         // We manually create a list of exported symbols to ensure we don't expose any more.
>         // The object files have far more public symbols than we actually want to export,
>         // so we hide them all here.

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/compiler/rustc_codegen_ssa/src/back/linker.rs
>                 writeln!(f, "\n  local:\n    *;\n}};")?;

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/compiler/rustc_codegen_ssa/src/back/linker.rs
>             self.link_arg("-exported_symbols_list").link_arg(path);

4. **How CPython calls `dlopen` (`Stated`):** At CPython `v3.14.10` and `v3.15.2` (`Include/internal/pycore_import.h`, `Python/dynload_shlib.c`), CPython initializes `dlopenflags` to `RTLD_NOW` alone — omitting both `RTLD_LOCAL` and `RTLD_GLOBAL` — unless user code calls `sys.setdlopenflags(...)`:

Source: https://raw.githubusercontent.com/python/cpython/5e58eaad7c58df58dfa8ea549c87996e01dd1077/Python/dynload_shlib.c
>     dlopenflags = _PyImport_GetDLOpenFlags(_PyInterpreterState_GET());
>
>     handle = dlopen(pathname, dlopenflags);

5. **Per-platform loader rules (`Stated` and `Inferred`):**
   - **glibc Linux (`x86_64`, `aarch64`):**
     - **Stated (`man-pages-6.20`, `dlopen(3)`, `https://git.kernel.org/pub/scm/docs/man-pages/man-pages.git/plain/man/man3/dlopen.3?h=man-pages-6.20`):** When neither `RTLD_LOCAL` nor `RTLD_GLOBAL` is passed, `RTLD_LOCAL` is the default. Even for an `RTLD_LOCAL` shared object, symbol references are searched in the main program's link map and previously `RTLD_GLOBAL`-loaded objects *before* the shared object itself and its dependencies (`RTLD_DEEPBIND` inverts that order). An `RTLD_LOCAL` object is promoted to `RTLD_GLOBAL` if reopened with `RTLD_GLOBAL` or depended on by an `RTLD_GLOBAL` object:

Source: https://git.kernel.org/pub/scm/docs/man-pages/man-pages.git/plain/man/man3/dlopen.3?h=man-pages-6.20
> Any global symbols in the executable that were placed into
> its dynamic symbol table by
> .BR ld (1)
> can also be used to resolve references in a dynamically loaded shared object.
     - **Stated (`gcc-16.2.0`, `invoke.texi`; `glibc-2.44`, `manual/dynlink.texi`):** Default-visibility ELF global symbols inside a shared object can be interposed by earlier definitions in the lookup scope. Additionally, GCC's C++ compiler emits `STB_GNU_UNIQUE` for template static data members and `static` local variables in inline functions; glibc binds `STB_GNU_UNIQUE` symbols across `RTLD_LOCAL` boundaries by name only in a per-`dlmopen`-namespace table (`_ns_unique_sym_table`), ignoring symbol versioning. Hidden visibility prevents creation of `STB_GNU_UNIQUE` symbols.

Source: https://sourceware.org/git/?p=glibc.git;a=blob_plain;hb=refs/tags/glibc-2.44;f=manual/dynlink.texi
> Be aware that as a special case of interposed symbols, symbols with the
> @code{STB_GNU_UNIQUE} binding type do not follow the usual ELF symbol
> namespace isolation rules: such symbols bind across @code{RTLD_LOCAL}
> boundaries.  Furthermore, symbol versioning is ignored for such symbols;
> they are bound by symbol name only.  All their definitions and uses must
> therefore be compatible.  Hidden visibility still prevents the creation
> of @code{STB_GNU_UNIQUE} symbols and can achieve isolation of
> incompatible definitions.

     - **Stated (`glibc-2.44`, `manual/dynlink.texi` — C++ exceptions and RTTI):** Even with hidden visibility, symbol versioning, `RTLD_LOCAL`, or `dlmopen`, glibc's documentation states that GNU-toolchain C++ exception handling and RTTI match by fully-qualified type name rather than symbol address:

Source: https://sourceware.org/git/?p=glibc.git;a=blob_plain;hb=refs/tags/glibc-2.44;f=manual/dynlink.texi
> C++ exception handling and run-time type information (RTTI), as
> implemented in the GNU toolchain, is not address-significant, and
> therefore is not affected by the symbol binding behaviour of the dynamic
> linker.  This means that types of the same fully-qualified name (in
> non-anonymous namespaces) are always considered the same from an
> exception-handling or RTTI perspective.  This is true even if the type
> information object or vtable has hidden symbol visibility, or the
> corresponding symbols are versioned under different symbol versions, or
> the symbols are not bound to the same objects due to the use of
> @code{RTLD_LOCAL} or @code{dlmopen}.

     - **Inferred (glibc Linux, if DuckDB were statically linked into a `rustc` `cdylib`):** Under default CPython `dlopen(RTLD_NOW)`, both `_duckdb` and a `rustc` `cdylib` load with `RTLD_LOCAL`. However, four mechanisms remain live depending on build and host behavior: (a) `rustc`'s `--version-script` (`local: *;`) localizes non-listed symbols from static archives at link time, **but** neither `gcc/doc/invoke.texi` nor `binutils/ld.texi` explicitly states whether `--version-script` converts `STB_GNU_UNIQUE` symbols already emitted into `libduckdb.a` object files (compiled by `libduckdb-sys` without `-fvisibility=hidden` or `-fno-gnu-unique`) into local bindings (**Follow-up 2**); (b) the GNU-toolchain exception/RTTI rule documented in the glibc manual reaches same-named `duckdb::` types in two copies built with the GNU toolchain regardless of symbol visibility, so what happens if an exception or `typeid` crosses or compares same-named `duckdb::` types across two differing versions is **Follow-up 2**; (c) if any code in the host process promotes `_duckdb` (or a host `libduckdb.so`) into the global scope via `sys.setdlopenflags(os.RTLD_GLOBAL)`, `LD_PRELOAD`, or a host binary linked against `libduckdb.so` (the uWSGI pattern in `cryptography#3804`), any non-local dynamic relocation in the `cdylib` would search the global scope before the `cdylib`'s local scope; (d) if `libduckdb-sys` instead used `download-lib` (dynamic `libduckdb.so` grafted into the wheel by `auditwheel`/`maturin` with a hash-suffixed SONAME), `rustc`'s `--version-script` does not touch symbols inside the grafted `libduckdb-<hash>.so`, and hash-suffixed SONAMEs prevent SONAME deduplication without renaming symbols or preventing global-before-local interposition or `STB_GNU_UNIQUE` coalescing (**Follow-ups 1, 2, 3**).
   - **musl Linux (`x86_64`, `aarch64`):**
     - **Stated (`musl-v1.2.6`, `include/dlfcn.h`, `ldso/dynlink.c`, `src/ldso/dlclose.c`; musl wiki, unpinnable, read 2026-12-04):** `RTLD_LOCAL` is `0` (default) and `RTLD_GLOBAL` is `256`. During `dlopen`, musl temporarily appends the loaded DSO and its `deps` to the global chain (`add_syms`), resolves non-`STB_LOCAL` symbols via `find_sym(head, ...)` starting at `head` (global chain first), and then calls `revert_syms` if `RTLD_GLOBAL` was not set. Musl has no `RTLD_DEEPBIND`, makes `dlclose` a no-op, and puts `STB_GNU_UNIQUE` into `OK_BINDS` alongside `STB_GLOBAL`/`STB_WEAK` with **no** separate cross-`RTLD_LOCAL` unique-symbol table.
     - **Stated (`auditwheel-6.8.2`, `musllinux-policy.json`):** Unlike `manylinux`, `musllinux_1_1` and `musllinux_1_2` exclude `libstdc++.so.6` and `libgcc_s.so.1` from `lib_whitelist` (`["libc.so", "libz.so.1"]`).
     - **Inferred (musl Linux):** Dynamically linked musl shares glibc's global-before-local lookup order (without `RTLD_DEEPBIND`), lacks glibc's cross-`RTLD_LOCAL` `STB_GNU_UNIQUE` table, and would be expected to lead `auditwheel`/`maturin` to graft `libstdc++.so.6` and `libgcc_s.so.1` into a `musllinux` wheel that links them dynamically (which `bundled`'s unkinded directive is expected to do in a non-static link; **Follow-up 7**). Note also that `duckdb` 2.0.1 publishes no `musllinux` wheels on PyPI, so a musl Python host with `duckdb` would have built `duckdb` from source (or installed a distro package). Confirming `.dynsym`, `STB_GNU_UNIQUE` behavior, and `libstdc++` grafting on musl requires a build (**Follow-ups 1, 3, 7**).
   - **macOS (`x86_64`, `arm64`):**
     - **Stated (`dyld-1378`, `ld.1`, `dlopen.3`, `DyldAPIs.cpp`, `Loader.cpp`; `ld64-957.1`, `linker.html`):** Apple's linker defaults to two-level namespace (`-two_levelnamespace`), binding each external reference to a specific defining library at link time. However, **two macOS rules cut across that**: (1) when neither `RTLD_GLOBAL` nor `RTLD_LOCAL` is passed to `dlopen(3)`, macOS defaults to **`RTLD_GLOBAL`** (not `RTLD_LOCAL`), and even when `RTLD_LOCAL` is passed, `dyld-1378` applies it only to the top-level dylib, not its dependent dylibs; (2) `dyld` performs **weak-definition coalescing** (`N_WEAK_DEF`, emitted for C++ templates, inline functions, vtables, and RTTI) across all loaded images not marked `hiddenFromFlat()`. Passing `-exported_symbols_list` (which `rustc` generates for `cdylib`s), `-unexported_symbol`, `-hidden-l<x>`, or `-fvisibility=hidden` marks excluded global symbols `__private_extern__` (hidden), removing them from the Mach-O export list.

Source: https://raw.githubusercontent.com/apple-oss-distributions/dyld/dyld-1378/doc/man/man3/dlopen.3
> If neither 
> RTLD_GLOBAL nor RTLD_LOCAL is specified, the default is RTLD_GLOBAL.

Source: https://raw.githubusercontent.com/apple-oss-distributions/dyld/dyld-1378/doc/man/man1/ld.1
> .It Fl exported_symbols_list Ar filename
> The specified
> .Ar filename
> contains a list of global symbol names that will remain as global symbols in the output file.
> All other global symbols will be treated as if they were marked as __private_extern__ (aka visibility=hidden)
> and will not be global in the output file.

     - **Inferred (macOS):** Composing CPython's `dlopen(pathname, RTLD_NOW)` with macOS's `RTLD_GLOBAL` default means CPython would be expected to load `_duckdb` (configured to export C API and mangled C++ symbols; **Follow-up 1**) **without** `hiddenFromFlat()`. If a second Mach-O image also exported `N_WEAK_DEF` DuckDB C++ symbols (for instance, a dynamically bundled `libduckdb.dylib` or an extension without `-exported_symbols_list`), `dyld` would coalesce those weak definitions across both images. When `rustc` builds a `cdylib` linking `libduckdb.a` statically and passes `-exported_symbols_list` naming only `PyInit__transectpy`, excluded symbols from `libduckdb.a` are documented by `ld(1)` to become `__private_extern__` (hidden) — which would remove them from both `RTLD_GLOBAL` and weak-def coalescing, subject to verification with `nm -gU`, `dyld_info -exports`, and `-no_weak_exports` (**Follow-ups 1, 4, 5**).

#### Global state (Python host)

**Stated (DuckDB core `v2.0.1`):**
- **Linked static extension registry:** `GetRegistryState()` (`src/main/extension/linked_extension_registry.cpp`) holds a function-local `static RegistryState state` populated by `duckdb_register_static_extension()` (and called during `dlopen` by `static_extension_autoregister.cpp` in `_duckdb` and `libduckdb-sys` `bundled`).
- **Default allocator singleton and `MallocTrim`:** `Allocator::DefaultAllocatorReference()` holds a `static shared_ptr<Allocator> DEFAULT_ALLOCATOR`; `Allocator::FlushAll()` purges all jemalloc arenas (`MALLCTL_ARENAS_ALL`) and calls `MallocTrim(0)` (glibc `malloc_trim`, affecting the process-wide glibc heap).
- **Bundled jemalloc (64-bit glibc Linux only):** Prefixed `duckdb_je_` with `--without-export`; used only through DuckDB's `Allocator` interface, does not replace global `malloc`, and leaves `OVERRIDE_NEW_DELETE` `FALSE` by default. Unused on macOS, Windows, and musl Linux. Configured via `DUCKDB_JE_MALLOC_CONF` (renamed from `MALLOC_CONF` "to avoid potential name clashes with other applications").
- **No signal handlers or `setlocale` found in core `src/`:** GitHub code searches of `duckdb/duckdb` under `src/` returned 0 matches for `sigaction`, `std::signal`, and `setlocale` (2026-12-05 UTC).
- **Environment variables:** `src/main/os_util.cpp` lists `HOME`, `USERPROFILE`, `SLURM_CPUS_ON_NODE`, `SLURM_MEM_PER_NODE`, `SLURM_MEM_PER_CPU`, `HTTP_PROXY`, `TZ`, plus `DUCKDB_JE_MALLOC_CONF`. `OSUtil::GetEnv` throws when `enable_external_access` is `false`; the HTTP secret provider's `TryGetEnv` calls `std::getenv` directly (reverted from `OSUtil::GetEnv` in `v2.0.1` via PR `duckdb#29007`):

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/src/main/secret/default_secrets.cpp (line breaks collapsed)
> static const char *TryGetEnv(const char *name) { const char *res = std::getenv(name);

- **Per-instance resource pools (uncoordinated across instances):** `TaskScheduler` is owned per `DatabaseInstance`. Each unconfigured `DatabaseInstance` independently defaults `memory_limit` to 80% of available/cgroup memory (`memory * 8 / 10`), `threads` to CPU core count, and `async_threads` to `min(4 * cores, 256)`.
- **File locking and `DBInstanceCache`:** `DBInstanceCache` is an instantiable object owning a `DatabaseFilePathManager` that rejects conflicting in-process opens of the same file (`Unique file handle conflict`). At the OS layer on POSIX, `LocalFileSystem` uses `fcntl(fd, F_SETLK, &fl)`.

**Stated (`duckdb-python` `v2.0.1`):**
- Consolidates all binding-level globals into one heap-allocated singleton `DuckDBPyModuleState` (`GetModuleState()`, never destroyed at exit), holding `default_connection`, `instance_cache`, `import_cache`, and Arrow/NumPy caches.
- As of v2.0 (`duckdb-python#680`), `import duckdb` opens no database and spawns no threads until first use, though `NB_MODULE` registers a `pthread_atfork` child handler (`AfterForkInChild`) and an `atexit` callback (`OnInterpreterExit`).
- Sets `NB_DOMAIN=duckdb` (`CMakeLists.txt`, PR `#784`) so its `nanobind` internals capsule in `PyInterpreterState_GetDict` is separate from other `nanobind` extensions.
- Binding state is still the process-wide `GetModuleState()` singleton; `duckdb-python#515` describes it as the seam to retarget for per-module state. **Inferred:** because `_duckdb` is declared with `NB_MODULE` and the build requires `nanobind>=3.0`, its CPython initialisation goes through nanobind's `module_new` (read at `v3.1.0`), which returns `PyModuleDef_Init` with a `Py_mod_exec` slot, and on 3.12+ declares multiple interpreters not supported. The exact `nanobind` version the released wheels were built with was not established:

Source: https://raw.githubusercontent.com/wjakob/nanobind/v3.1.0/src/nb_internals.cpp
>     s[i++] = { Py_mod_exec, exec };

**Inferred (Python host global state with two DuckDB copies):**
- Even if all C and C++ symbols between `_duckdb` and a second DuckDB copy were completely distinct, process-level resources remain shared: (1) unconfigured instances each default to a memory limit of 80% of available memory, `threads` of `cores`, and `async_threads` of `min(4 * cores, 256)`, sized independently, so two instances could contend for memory and CPU depending on workload; observed use and thread counts are not established (**Follow-up 8**); (2) on 64-bit glibc Linux, `Allocator::FlushAll()` calls process-wide `malloc_trim(0)`, and `DUCKDB_JE_MALLOC_CONF` applies to any copy compiled with bundled jemalloc; (3) because each copy has its own `DBInstanceCache`/`DatabaseFilePathManager`, POSIX `fcntl(F_SETLK)` is per-process, so if both copies ever opened the *same* database file, closing one descriptor could drop the other's POSIX lock (**Follow-up 9**; compare SQLite Section 2.3 in C10) — whereas if the client's local databases live at paths private to the client, the host's DuckDB does not open them unless some path leads it to the same underlying file; (4) `_duckdb`'s `NB_DOMAIN=duckdb` does not interact with a PyO3 extension.

#### Extensions (Python host)

**Stated:** Both `duckdb-python` (`v2.0.1`) and `libduckdb-sys` `bundled` (`v1.20001.0`) enable `DUCKDB_EXTENSION_AUTOINSTALL_DEFAULT=1` and `DUCKDB_EXTENSION_AUTOLOAD_DEFAULT=1` at compile time, and DuckDB's `settings.json` defaults both `autoinstall_known_extensions` and `autoload_known_extensions` to `true`. `DynamicExtensionProvider` loads extensions via `dlopen(dopen_from.c_str(), RTLD_NOW | RTLD_LOCAL)` and verifies a 512-byte metadata footer (platform, signature, and version: exact DuckDB version/commit for `CPP` and `C_STRUCT_UNSTABLE` including all C API v2 extensions, or v1 C API semver `<= 1.5.6` for `C_STRUCT`).

**Stated (how loaded extensions resolve DuckDB symbols):**
- **Distributed C++ extensions (`EXTENSION_STATIC_BUILD=1`):** `extension/extension_build_tools.cmake` states this is the main distribution mode: DuckDB itself (`duckdb_static`) is statically linked into *each* loadable extension binary (with non-entrypoint symbols hidden via `CXX_VISIBILITY_PRESET hidden` and `-Wl,-exported_symbol` on macOS or `--version-script`/`--exclude-libs,ALL` on Linux) specifically because DuckDB may have been loaded with `RTLD_LOCAL`.
- **Unlinked C++ extensions (`EXTENSION_STATIC_BUILD=0`):** DuckDB symbols are left unresolved and resolved by the dynamic loader at `dlopen` time against the loading binary.
- **C API extensions (`C_STRUCT` / `C_STRUCT_UNSTABLE`):** Do not link DuckDB symbols at all; on load, the engine passes a `duckdb_extension_access` callback returning a function-pointer struct (`duckdb_ext_api_v1`, copied into the extension's `duckdb_ext_api` static). Stated rationale from `samansmink` (`MEMBER`, PR `duckdb#12682`): avoiding `RTLD_GLOBAL` hacks, avoiding statically linking DuckDB into every extension, enabling non-C++ languages, and giving v1 extensions cross-version ABI stability.

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/extension/extension_build_tools.cmake
>     # 1. EXTENSION_STATIC_BUILD=1
>     #    DuckDB is statically linked into each extension binary. This increases portability because in several situations
>     #    DuckDB itself may have been loaded with RTLD_LOCAL. This is currently the main way we distribute the loadable
>     #    extension binaries

**Stated (extension paths and platform names):** By default, extensions install under `~/.duckdb/extensions/<duckdb_version>/<platform_name>/`, where `<duckdb_version>` is the release tag (e.g. `v2.0.1`) or 10-character commit hash, and `<platform_name>` is `linux_amd64`, `linux_arm64`, `linux_amd64_musl`, `linux_arm64_musl`, `osx_amd64`, or `osx_arm64` (legacy `linux_amd64_gcc4` was retired in v1.3.0 via `duckdb#16956`). `docs/2.0/extensions/installing_extensions.md` states this directory is shared across clients of the **same** DuckDB version and platform and separate across **different** versions.

**Inferred:** Two copies of DuckDB of *different* versions look in different `<duckdb_version>` subdirectories under `~/.duckdb/extensions/` by default; two copies of the *same* version and platform share the directory unless configured otherwise (`extension_directories`). `enable_external_access = false` (which `settings.json` describes as covering `"loading/installing modules"`), or omitting `libduckdb_loadable_extensions.a` at link time, bears on installing and loading altogether. `autoinstall_known_extensions = false` and `autoload_known_extensions = false` are described only as governing automatic installation and loading; `docs/2.0/extensions/overview.md` documents explicit `INSTALL` and `LOAD` as a separate method. An `EXTENSION_STATIC_BUILD=0` C++ extension loaded dynamically would depend on exported symbols in the loading process; testing both `CPP` and `C_STRUCT` extensions under two loaded DuckDB copies is **Follow-up 10**.

#### Writes outside the database files (Python host)

Research 17 (P10) already records the WAL (`<database_filename>.wal`) and temporary spill directory (`<database_filename>.tmp/` or `.tmp/`). Beyond those, `docs/2.0/operations_manual/footprint_of_duckdb/files_created_by_duckdb.md` (`Stated`) lists five global locations under `~`:

| Path | Purpose (`Stated`, `docs/2.0`) | Shared across versions? | Shared across clients? |
| --- | --- | --- | --- |
| `~/.duckdbrc` | Startup SQL/dot commands | Yes | CLI only |
| `~/.duckdb_history` | Command history | Yes | CLI only |
| `~/.duckdb/extensions` | Installed extension binaries (`<version>/<platform>/`) | No | Yes (same version & platform) |
| `~/.duckdb/stored_secrets` | Persistent secrets (unencrypted by default) | Yes | Yes |
| `~/.duckdb/extension_repositories` | Custom extension repository JSON + pinned keys (`v2.0+`) | Yes (`v2.0+`) | Yes |

**Stated:** External file cache spilling (`external_file_cache_spill`) defaults to `false`, and non-CLI logging defaults to in-memory storage (writing files only if explicitly configured). Settings that move or disable external disk access (`src/common/settings.json`, `docs/2.0/`):
- `extension_directories` (`VARCHAR[]`, replaces deprecated singular `extension_directory` in 2.0): relocates extension install/load roots (still appending `<version>/<platform>`).
- `extension_repository_directory` and `allow_extension_repositories = 'forbidden'` (`v2.0+`): relocates the directory; `'forbidden'` means no repository can be added and all custom repositories are distrusted:

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/extensions/extension_repositories.md
> * `forbidden`: no repository can be added, and all custom repositories are distrusted.

  `GetRepositories` in `extension_repository_manager.cpp` still reads existing definitions without an access check. Its comment's "installed and loaded" wording does not hold for `'forbidden'`, where `TrustsExistingRepositories` returns `false`:

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/src/main/extension/extension_repository_manager.cpp
> 	// note that existing repositories are always readable, even when adding new ones is not allowed: extensions from
> 	// repositories that were created earlier can still be installed and loaded

- `secret_directory` and `allow_persistent_secrets = false`: relocates or disables `~/.duckdb/stored_secrets`.
- `temp_directory` and `use_temporary_directory = false`: relocates or disables spill files.
- `autoinstall_known_extensions = false` and `autoload_known_extensions = false`: disables automatic extension download and loading.
- `enable_external_access = false`: blocks external state access (extension install/load, `COPY`, CSV readers, `OSUtil::GetEnv`). It is read at a different point from `allow_persistent_secrets`:

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/operations_manual/securing_duckdb/overview.md
> The Secrets Manager opens its persistent storage directory (`secret_directory`, by default `~/.duckdb/stored_secrets`) the first time secrets are used in a database, not when the database is opened. If that first use happens after `enable_external_access` has been set to `false`, the access to the local file system fails and the Secrets Manager remains unusable for the rest of the session.

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/src/main/secret/secret_manager.cpp (line breaks collapsed)
> if (config.allow_persistent_secrets) { LoadSecretStorageInternal( make_uniq<LocalFileSecretStorage>(*this, *transaction.db, LOCAL_FILE_STORAGE_NAME, config.secret_path)); }

- `lock_configuration = true`: prevents subsequent configuration changes.
- **`home_directory`:** Both `installing_extensions.md` and `secrets_manager.md` explicitly state that setting `home_directory` has **no effect** on the location of extensions or persistent secrets.

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/extensions/installing_extensions.md
> Note that setting the value of the `home_directory` configuration option has no effect on the location of the extensions.

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/configuration/secrets_manager.md
> Note that setting the value of the `home_directory` configuration option has no effect on the location of the secrets.

**Inferred:** With default settings, an embedded DuckDB instance can read or write `~/.duckdb/stored_secrets`, `~/.duckdb/extension_repositories`, and `~/.duckdb/extensions/` — the default locations a host's DuckDB also uses (for extensions, per version and platform). For extensions, setting `autoload_known_extensions` and `autoinstall_known_extensions` to `false` covers only automatic use; explicit `INSTALL`/`LOAD` is documented separately, and `enable_external_access = false` covers extension install and load. For secrets, the documented effect of `enable_external_access = false` depends on whether secrets were used before it was set. Whether existing custom repository files can still be read under it is not established here. What each setting leaves readable or writable at runtime is **Follow-up 18**.

### 2.2 Rust host (host's own dependencies include DuckDB, or host loads a plugin)

#### Cargo dependency graph rules (the first gate, before the OS linker runs)

For a Rust host that depends on `transect` (a Rust library crate) while also depending on `duckdb` or `libduckdb-sys` itself, Cargo resolves a single dependency graph before any object file reaches the system linker. Three **Stated** rules govern that graph:

1. **Cargo's `links` rule (`rust-lang/cargo` `3acc79c`, `build-scripts.md`, `resolver.md`):** Cargo allows at most **one** package per `links` value in a dependency graph, returning a resolver error if no graph satisfies that constraint. Its stated purpose is preventing duplicate native symbols:

Source: https://raw.githubusercontent.com/rust-lang/cargo/3acc79c0c841844675bc53a605922dbfc441e750/doc/book/src/reference/build-scripts.md
> Primarily, Cargo requires that there is at most one package per `links` value.
> In other words, it is forbidden to have two packages link to the same native
> library. This helps prevent duplicate symbols between crates. Note, however,
> that there are [conventions in place](#-sys-packages) to alleviate this.

   `libduckdb-sys` `v1.20001.0` declares `links = "duckdb"` (added in PR `duckdb-rs#753`, commit `0740713625`, authored by `frhack`, `CONTRIBUTOR`, merged by `mlafeldt`, `MEMBER` — whose stated rationale was exporting `DEP_DUCKDB_INCLUDE` for downstream C/C++ build scripts, without discussing duplicate symbols):

Source: https://raw.githubusercontent.com/duckdb/duckdb-rs/v1.20001.0/crates/libduckdb-sys/Cargo.toml
> links = "duckdb"

2. **`duckdb-rs` version scheme vs. Cargo's SemVer unification (`Stated`):** Since `v1.10500.0` (DuckDB `v1.5.0`), `duckdb` and `libduckdb-sys` encode DuckDB's version in the second SemVer component (`1.MAJOR_MINOR_PATCH.x`) and recommend tilde requirements (`~1.20001.0`) so dependents do not jump DuckDB versions (`README.md`; stated rationale by `Maxxen`, `MEMBER`, in `duckdb-rs#709`: DuckDB does not follow SemVer and crate patch fixes need to ship independently). Cargo (`resolver.md`) unifies SemVer-compatible versions (within `>=1.0.0, <2.0.0`) and errors if two compatible requirements conflict:

Source: https://raw.githubusercontent.com/rust-lang/cargo/3acc79c0c841844675bc53a605922dbfc441e750/doc/book/src/reference/resolver.md
> Cargo assumes packages follow [SemVer] and will unify dependency versions if they are
> [SemVer] compatible according to the [Caret version requirements].
> If two compatible versions cannot be unified because of conflicting version requirements,
> Cargo will error.

3. **Cargo feature unification (`Stated`, `features.md`):** Cargo builds a single copy of a shared dependency with the **union** of the features enabled on it; resolver version `"2"` avoids unifying features of inactive target-specific dependencies, of build-dependencies and proc-macros (with normal dependencies), and of inactive dev-dependencies.

**Inferred (consequences for a Rust host if `libtransect` depended on `duckdb` / `libduckdb-sys`):**
- **Two versions of `libduckdb-sys` in one Cargo graph.** Because `1.10506.x` and `1.20001.x` share major version `1`, Cargo treats them as SemVer-compatible: if the host specifies `~1.10506` and the library specifies `~1.20001`, Cargo fails resolution rather than compiling two versions. If the host uses a caret requirement (`"1.10506.0"`), Cargo unifies both onto one `1.20001.x` — affecting the host's DuckDB version. (Decision 0005 also prescribes caret ranges for workspace dependencies.) **Inferred:** Cargo's `links` rule applies only where both packages declare the value. By the registry metadata below (`https://crates.io/api/v1/crates/libduckdb-sys`, unpinnable, read 2026-12-04 UTC), 45 of 55 published `libduckdb-sys` versions declare no `links` value (`lib_links: null`, including all `0.x` releases and `1.4.5`, published after `1.10503.0`). A graph holding one of those and a SemVer-incompatible version that declares `links = "duckdb"` (for example `0.10.2` and `1.20001.0`) is therefore not rejected by Cargo's `links` rule; whether it resolves and links is **Follow-up 6**:

| `libduckdb-sys` published versions (`crates.io` registry metadata, read 2026-12-04 UTC) | `lib_links` |
| --- | --- |
| all `0.x`; `1.0.0`–`1.4.5`; `1.10500.0`–`1.10502.0` (45 versions) | none |
| `1.10503.0`–`1.10506.1`; `1.20000.0`–`1.20001.0` (10 versions) | `duckdb` |

- **Feature unification affects the host's linking mode.** If, as normal dependencies for the same target, the library enables `bundled` while the host leaves `default` (`download-lib`), Cargo unifies both features onto the single `libduckdb-sys`: `build.rs` takes `#[cfg(feature = "bundled")]` (forcing static bundled compilation onto the host) while still compiling `ureq`/`rustls` build-dependencies from the host's default features. Conversely, if either side enables `bundled-cmake` (which panics on crates.io packages and musl) or `loadable-extension` (which replaces client C API calls with uninitialized vtable panics), that feature unifies across the whole graph.
- **Separate C/C++ build without `links = "duckdb"`:** Even if a library bypassed `libduckdb-sys` with a custom build script, or an older `libduckdb-sys`, declaring no `links = "duckdb"` (or a distinct `links` value), linking two static copies of unprefixed `duckdb::` / `duckdb_*` symbols directly into a single Rust binary (`bin`) would put both sets of unprefixed object symbols into the same static link unit unless all symbols of one copy were renamed or made local (`STB_LOCAL` on ELF) (**Follow-up 6**). **Inferred:** because a local symbol is not visible outside its object file (quoted below) and `libduckdb.a` holds many objects, localising would also have to keep that copy's cross-object references and its callers' `duckdb_*` references resolving, for example by combining the objects first; no method was built or checked (**Follow-up 6(d)**). Hidden visibility is not an alternative within one link unit on ELF — the ELF gABI states (`https://gabi.xinuos.com/elf/05-symtab.html`, unpinnable, read 2026-12-05 UTC):

Source: https://gabi.xinuos.com/elf/05-symtab.html (line breaks collapsed)
> None of the visibility attributes affects resolution of symbols within an executable or shared object during link-editing – such resolution is controlled by the binding type.

Source: https://gabi.xinuos.com/elf/05-symtab.html (line breaks collapsed)
> Local symbols are not visible outside the object file containing their definition. Local symbols of the same name may exist in multiple files without interfering with each other.

  Mach-O intra-link behavior for two static copies is not established here and remains **Follow-up 6(d)**.

#### Symbols per platform (Rust host binary)

- **Stated (`rust-1.100.1`, `linker.rs`, `export-executable-symbols.md`; `man-pages-6.20`, `dlopen(3)`):** By default, a Rust `bin` does **not** pass `-rdynamic` or `--dynamic-list` (that requires `-C link-args=-rdynamic` or unstable `-Zexport-executable-symbols`). On ELF, symbols statically linked into the main executable enter `.dynsym` (and thus the global lookup scope for `dlopen`ed libraries) only if `-rdynamic`/`--export-dynamic` was passed or `ld(1)` recorded a dependency on them from another dynamic object.
- **Stated (`rust-1.100.1`, `linker.rs`, macOS):** For an executable, `rustc`'s GCC-style linker path (which includes Darwin) writes no export list unless the target overrides export symbols or `-Zexport-executable-symbols` is set:

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/compiler/rustc_codegen_ssa/src/back/linker.rs (line breaks collapsed)
> if self.sess.target.override_export_symbols.is_none() && !should_export_executable_symbols { return; }

  **Unverified:** whether either Apple target (`x86_64-apple-darwin`, `aarch64-apple-darwin`) sets that override, and which `libduckdb.a` symbols (weak definitions included) a macOS Rust `bin` exports (**Follow-up 6(b)**).
- **Stated (`musl-v1.2.6`, `src/ldso/dlopen.c`; `rust-lang/reference`, `src/linkage.md`):** On `x86_64-unknown-linux-musl` (static CRT `+crt-static` by default), musl's static `dlopen` is a stub returning `NULL` (`"Dynamic loading not supported"`). **Inferred:** a `+crt-static` musl Rust host binary cannot dynamically load DuckDB extensions via `dlopen` at all (`libduckdb-sys` post-pin PR #968 also rejects `download-lib` under `+crt-static`).
- **Stated (`zstd-rs#363`, Section 6 C8):** Even when a Rust `-sys` crate compiles its bundled archive with `-fvisibility=hidden`, if a Rust `bin` also links a DSO that dynamically expects the same symbol name, GNU `ld` fails the final link with `hidden symbol ... is referenced by DSO`. **Inferred:** hiding DuckDB symbols inside a static archive linked into a Rust host binary that also dynamically links `libduckdb.so` risks the same link error (**Follow-up 11**).

#### Global state, extensions, and writes outside database files (Rust host)

**Inferred:** If a Rust host and `transect` were unified onto one `libduckdb-sys` in one Cargo graph, they would share one DuckDB binary, one `GetRegistryState()`, one `DEFAULT_ALLOCATOR`, and (if enabled) one `duckdb_je_` jemalloc instance — with each `Connection`/`Database` instance still allocating independent `threads`, `async_threads`, and `memory_limit` defaults, and sharing `~/.duckdb/extensions/<version>/<platform>/`, `~/.duckdb/stored_secrets`, and `~/.duckdb/extension_repositories` unless configured otherwise. If two copies somehow lived in one Rust process (e.g., via a `dlopen`ed plugin), the same per-process state, `fcntl(F_SETLK)` file-lock, and external-write observations from Section 2.1 apply (**Follow-ups 6 (including 6(e)), 8, 9, 10**).

---

## 3. Storage format across versions

Because `docs/specs/transect-client.allium` keeps the local databases' on-disk form private to the client and `CONTEXT.md` notes it is undecided whether the collector receives files as stored on disk or an intermediary format, storage format compatibility across DuckDB versions bears on both local persistence and any future file transfer.

### 3.1 Backward and forward compatibility promises (`duckdb@v2.0.1`, `duckdb-web@abe8ff7`)

**Stated:** DuckDB introduced storage backward compatibility in **v0.10.0** (reading files back to **v0.9.x**, storage version `64`), with the stated goal that newer versions read files created by earlier versions from that point onward. Forward compatibility (an older DuckDB reading a file created by a newer DuckDB) is **best effort**, and DuckDB 2.0 broke default forward compatibility by raising the default storage version for new files from `64` (`v1.0.0`) to `69` (`v2.0.0`):

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/internals/storage.md
> _Backward compatibility_ refers to the ability of a newer DuckDB version to read storage files created by an older DuckDB version. Version 0.10 is the first release of DuckDB that supports backward compatibility in the storage format. DuckDB 0.10 can read and operate on files created by the previous DuckDB version – DuckDB 0.9.

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/internals/storage.md
> Forward compatibility is provided on a **best effort** basis. While stability of the storage format is important – there are still many improvements and innovations that we want to make to the storage format in the future. As such, forward compatibility may be (partially) broken on occasion.

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/internals/storage.md
> > Warning DuckDB versions before 2.0 cannot read database files that use the v2.0.0 storage format, which DuckDB 2.0 uses by default for new database files. See [Default Storage Version](#default-storage-version) and the [migration guide]({% link docs/2.0/operations_manual/migration.md %}#storage-format).

**Stated why (compatibility promise):** In the DuckDB v1.0.0 announcement (`2024-06-03`), co-creator Mark Raasveldt stated:

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/_posts/2024-06-03-announcing-duckdb-100.md
> This led to the suboptimal situation that whenever a new DuckDB version was released, the files created with the old version did not work with the new DuckDB version and had to be manually upgraded. This problem was addressed in v0.10.0 back in February – where we introduced [backward compatibility and limited forward compatibility for DuckDB’s storage format]({% post_url 2024-02-13-announcing-duckdb-0100 %}#backward-compatibility). This feature has now been used in the wild for a while without serious issues – providing us with the confidence to offer a guarantee that DuckDB files created with DuckDB 1.0.0 will be compatible with future DuckDB versions.

### 3.2 Storage version table, defaults, upgrades, errors, and WAL (`Stated`)

In `src/storage/storage_info.cpp` at `v2.0.1`, `VERSION_NUMBER = 69`, `VERSION_NUMBER_LOWER = 64`, `VERSION_NUMBER_UPPER = 69`, and `DEFAULT_STORAGE_VERSION_INFO = StorageVersion::V2_0_0`. From `docs/2.0/internals/storage.md`:

| Storage version | DuckDB version(s) |
| ---: | --- |
| 69 | `v2.0.x` (default for new files in `v2.0+`; main header writes sentinel `999` and stores actual version in database headers) |
| 68 | `v1.5.x` |
| 67 | `v1.4.x` |
| 66 | `v1.3.x` |
| 65 | `v1.2.x` |
| 64 | `v0.9.x`, `v0.10.x`, `v1.0.0`, `v1.1.x` (default for new files in `v1.0`–`v1.5`) |
| 51 and below | `v0.8.x` down to `v0.2.1` (version 1); unreadable by `v2.0.1` |

- **Selecting an older format (`STORAGE_VERSION` / `storage_compatibility_version`):** Added in DuckDB 1.2.0 (`ATTACH 'file.db' (STORAGE_VERSION 'v1.0.0')` or configuration `storage_compatibility_version`). At v2.0, the default for *new* files is `v2.0.0` (version 69).
- **Existing files are not silently upgraded on open/write:** Opening and writing to an older database file preserves its storage version so older DuckDB versions can still read it unless explicitly bumped:

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/operations_manual/migration.md
> The other direction keeps working: DuckDB 2.0.0 can read and write existing database files created by earlier versions.
> These files keep their storage version when v2.0.0 writes to them, so they remain readable by the earlier version.

- **Error for a storage version outside the reader's range (`src/storage/single_file_block_manager.cpp` at `v2.0.1`; pre-2.0 readers not inspected):**

Source: https://raw.githubusercontent.com/duckdb/duckdb/v2.0.1/src/storage/single_file_block_manager.cpp
> 	throw IOException(
> 	    "Trying to read a database file with storage version number %lld, but we can only read storage versions "
> 	    "between %lld and %lld.\n"
> 	    "The database file was created with %s.\n\n"
> 	    "Newer DuckDB version might introduce backward incompatible changes (possibly guarded by compatibility "
> 	    "settings).\n"
> 	    "See the storage page for migration strategy and more information: https://duckdb.org/internals/storage",
> 	    version_number, VERSION_NUMBER_LOWER, VERSION_NUMBER_UPPER, version_text);

- **WAL versioning (`src/storage/write_ahead_log.cpp`, `wal_replay.cpp`):** The WAL carries its own version entry: `1` (legacy unchecksummed), `2` (`WAL_VERSION_NUMBER`, checksummed unencrypted), and `3` (`WAL_ENCRYPTED_VERSION_NUMBER`, encrypted). **No statement found** (in `docs/2.0/internals/storage.md`) on replaying one DuckDB version's uncheckpointed WAL with another (**Follow-up 19**).
- **Moving between versions (`docs/2.0/internals/storage.md`):** Documented mechanisms are `EXPORT DATABASE` / `IMPORT DATABASE` across incompatible versions, or `ATTACH ... (STORAGE_VERSION ...)` with `COPY FROM DATABASE` (v1.2.0+).
- **C API stability promise (`api_spec/VERSIONING.md`, `duckdb.h`, `docs/2.0/clients/c/v2/overview.md`):** Every C API v1 function has a lifecycle (`unstable`, `stable`, `deprecated`, `removed`); `stable` promises frozen signature and extension vtable ABI slot (v1 defaults to `1.5.6` at DuckDB `v2.0.1`). C API v2 (`duckdb_v2.h`) is explicitly marked unstable (`DUCKDB_V2_API_ALLOW_UNSTABLE`).

---
## 4. The six targets, `abi3`, and free-threaded Python

### 4.1 Per-target summary across decision 0007's six targets

The table below collects stated platform, wheel-policy, and DuckDB `v2.0.1` / `libduckdb-sys` `v1.20001.0` facts for the six targets decision 0007 intends to ship (`deny.toml`). No cell records an isolation verdict; every question requiring a build or binary inspection points to a follow-up.

| Target | Loader & CPython `dlopen(RTLD_NOW)` default scope | Cross-`RTLD_LOCAL` / weak-symbol rule | `rustc` `cdylib` export limiter (`rust-1.100.1`) | Wheel C++ runtime policy (`auditwheel-6.8.2` / `delocate-0.13.0`) | DuckDB `v2.0.1` prebuilt libs & PyPI `duckdb` 2.0.1 wheel | `libduckdb-sys` `v1.20001.0` & DuckDB core notes |
| --- | --- | --- | --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | glibc ELF; `RTLD_LOCAL` default (`man-pages-6.20`); global scope searched before local | `STB_GNU_UNIQUE` binds across `RTLD_LOCAL` (`glibc-2.44`); hidden visibility prevents emission; GNU-toolchain exception/RTTI matching is by type name regardless of visibility (**Follow-up 2**) | `--version-script` (`local: *;`) | `manylinux` allows external `libstdc++.so.6` & `libgcc_s.so.1` up to policy symbol-version ceiling | Shared & static `.tar.gz` on GitHub; PyPI `cp311` + `cp312-abi3` `manylinux_2_28` wheels | `bundled`, `bundled-cmake`, `download-lib` supported; jemalloc enabled in core (added to `bundled` post-pin PR #968); **Follow-ups 1, 2, 7** |
| `aarch64-unknown-linux-gnu` | glibc ELF; `RTLD_LOCAL` default; global scope searched before local | `STB_GNU_UNIQUE` binds across `RTLD_LOCAL`; hidden visibility prevents emission; GNU-toolchain exception/RTTI matching is by type name regardless of visibility (**Follow-up 2**) | `--version-script` (`local: *;`) | `manylinux` allows external `libstdc++.so.6` & `libgcc_s.so.1` up to policy symbol-version ceiling | Shared & static `.tar.gz` on GitHub; PyPI `cp311` + `cp312-abi3` `manylinux_2_28` wheels | Same as `x86_64` glibc; **Follow-ups 1, 2, 7** |
| `x86_64-unknown-linux-musl` | musl ELF (`v1.2.6`); `RTLD_LOCAL` default; global chain searched first; no `RTLD_DEEPBIND`; `dlclose` no-op; static `+crt-static` has stub `dlopen` | No separate `STB_GNU_UNIQUE` table (`OK_BINDS` uses normal `find_sym`; **Follow-up 3**) | `--version-script` (`local: *;`) | `musllinux_1_1`/`1_2` `lib_whitelist` is `["libc.so", "libz.so.1"]` only — `libstdc++.so.6` & `libgcc_s.so.1` would be expected to be grafted by `auditwheel`/`maturin` if linked dynamically (**Follow-up 7**) | Shared & static `-musl.tar.gz` on GitHub; **0** `musllinux` wheels on PyPI | `bundled` has no musl guard (names `stdc++` with no link kind via `cc-rs`; resolved linkage: **Follow-ups 6, 7**); `bundled-cmake` panics on non-`gnu`; `download-lib` fails at `v1.20001.0` (added post-pin PR #968, requires `-crt-static`); no jemalloc; DuckDB's build docs report lower musl performance, for some workloads (quoted below); **Follow-ups 1, 3, 6, 7** |
| `aarch64-unknown-linux-musl` | musl ELF (`v1.2.6`); same loader rules as `x86_64` musl (`crt-static` default check: **Follow-up 6**) | No separate `STB_GNU_UNIQUE` table (**Follow-up 3**) | `--version-script` (`local: *;`) | Same `musllinux` policy: `libstdc++.so.6` & `libgcc_s.so.1` excluded from whitelist (**Follow-up 7**) | Shared & static `-musl.tar.gz` on GitHub; **0** `musllinux` wheels on PyPI | Same as `x86_64` musl; **Follow-ups 1, 3, 6, 7** |
| `x86_64-apple-darwin` | macOS `dyld-1378`; two-level namespace default; `dlopen` defaults to **`RTLD_GLOBAL`** (not `RTLD_LOCAL`) (**Follow-up 4**) | `N_WEAK_DEF` (C++ templates/inlines/vtables/RTTI) coalesced across all non-`hiddenFromFlat()` images | `-exported_symbols_list` (marks excluded symbols `__private_extern__`; **Follow-up 5**) | System `/usr/lib/libc++.1.dylib` excluded by `delocate`; non-system dylibs copied & given `/DLC/` unique `install_name_id` | Shared & static `.tar.gz` + universal shared on GitHub; PyPI `cp311` + `cp312-abi3` `x86_64` & `universal2` wheels | `bundled`, `bundled-cmake`, `download-lib` supported; no jemalloc; DuckDB 2.0 marks `osx_amd64` **deprecated** and scheduled to be dropped in DuckDB 2.1; **Follow-ups 1, 4, 5** |
| `aarch64-apple-darwin` | macOS `dyld-1378`; two-level namespace default; `dlopen` defaults to **`RTLD_GLOBAL`** (**Follow-up 4**) | `N_WEAK_DEF` coalesced across all non-`hiddenFromFlat()` images | `-exported_symbols_list` (**Follow-up 5**) | System `libc++.1.dylib` excluded by `delocate`; non-system dylibs copied & given `/DLC/` unique `install_name_id` | Shared & static `.tar.gz` + universal shared on GitHub; PyPI `cp311` + `cp312-abi3` `arm64` & `universal2` wheels | `bundled`, `bundled-cmake`, `download-lib` supported; no jemalloc; **Follow-ups 1, 4, 5** |

**Stated (`duckdb-web@abe8ff7`, `docs/2.0/dev/building/linux.md`, musl performance):**

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/dev/building/linux.md
> DuckDB binaries built with musl libc have lower performance compared to the glibc variants: for some workloads, the slowdown can be more than 5×.

### 4.2 `abi3` (Limited API)

**Stated (`python/peps 11c90dd2`, `pep-0384.rst`; `CPython v3.15.2`, `Doc/c-api/stable.rst`):** PEP 384 defines an ABI for **CPython's C API** only so a compiled extension can load across multiple Python 3.x minor releases. It makes no promise about a module's other native libraries or symbol visibility, and `Doc/c-api/stable.rst` notes that ABI stability also depends on compiler, lower-level libraries, and compiler options ("platform"):

Source: https://raw.githubusercontent.com/python/cpython/5e58eaad7c58df58dfa8ea549c87996e01dd1077/Doc/c-api/stable.rst
> ABI stability depends not only on Python, but also on the compiler used,
> lower-level libraries and compiler options. For the purposes of
> the :ref:`Stable ABIs <stable-abi>`, these details define a “platform”.

**Stated (`PyO3 v0.30.1`, `guide/src/features.md`; `duckdb/duckdb-python` `v2.0.1`):** PyO3's `abi3-py311` pins the minimum GIL-enabled CPython version to 3.11. On the host side, `duckdb` `2.0.1` itself switched in October 2026 (`duckdb-python#672`, `#673`) to shipping 7 `cp312-abi3` wheels (covering 3.12–3.15, audited with `abi3audit --strict`) alongside 7 `cp311-cp311` wheels (because `nanobind` supports the limited API only from 3.12). **Stated (`auditwheel-6.8.2`, `https://raw.githubusercontent.com/pypa/auditwheel/6.8.2/src/auditwheel/policy/manylinux-policy.json`):** the `manylinux_2_28` entry's `symbol_versions` for `x86_64` and `aarch64` end at `GLIBC` `2.28` and `GLIBCXX` `3.4.24`. **Inferred:** `abi3` neither adds nor removes dynamic-linker symbol isolation for native code linked into either extension module; however, because a single `cp311-abi3` wheel runs across CPython 3.11–3.15+ while `manylinux` symbol-version ceilings (`GLIBC_2.28`, `GLIBCXX_3.4.24`) remain fixed at wheel build time, any bundled C++ library must respect the chosen `manylinux` floor (**Follow-up 7**).

### 4.3 Where free-threaded Python changes an answer

**Stated (`python/peps 11c90dd2`, `pep-0703.rst`, `pep-0803.rst`, `pep-0809.rst`; `CPython v3.14.10` / `v3.15.2`; `PyO3 v0.30.1`; `maturin-v1.16.0`):**
1. **Through CPython 3.14:** PEP 703 states free-threaded CPython is incompatible with `abi3` because `PyObject` header changes for biased reference counting broke the `abi3` layout; CPython 3.14 (`Doc/howto/free-threading-extensions.rst`) confirms free-threaded builds have no stable ABI through 3.14 and require version-specific wheels (`cp314-cp314t`).
2. **In CPython 3.15 (PEP 803 `abi3t` is Final):** On 2026-03-30, PEP 803 (`"abi3t": Stable ABI for Free-Threaded Builds`, Petr Viktorin & Nathan Goldbaum) reached `Status: Final` targeting Python 3.15 (while PEP 809 `abi2026` was `Withdrawn` in favour of PEP 803). `abi3t` is a separate stable ABI from `abi3`: `abi3` remains GIL-enabled only and free-threaded CPython 3.15+ rejects non-free-threading `abi3` extensions, whereas `abi3t` makes `PyObject` opaque, and an extension built for both ABIs, tagged `abi3.abi3t`, runs on both free-threaded and GIL-enabled CPython 3.15+:

Source: https://raw.githubusercontent.com/python/peps/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0803.rst
> In practice, ``abi3t`` 3.15 will be compatible with ``abi3`` 3.15.
> Extension authors are encouraged to explicitly compile for both ABIs at once,
> and signal compatibility using the wheel tag ``abi3.abi3t``.

Source: https://raw.githubusercontent.com/python/peps/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0803.rst (line breaks collapsed)
> Extensions built for ``abi3`` :samp:`3.{x}` will be compatible with *GIL-enabled* builds of CPython :samp:`3.{x}` and above.

Source: https://raw.githubusercontent.com/python/peps/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0803.rst (line breaks collapsed)
> Additionally, in free-threaded builds, :c:func:`PyModuleDef_Init` will detect extensions using the non-free-threading Stable ABI, emit an informative message when one is loaded, *and* raise an exception.

3. **PyO3 and maturin support:** PyO3 `v0.30.1` supports free-threaded Python (defaulting to `gil_used = false`) and provides `abi3t` / `abi3t-py315` alongside `abi3` / `abi3-py311`. `maturin` `v1.16.0` supports both, but a single `maturin build` picks at most one stable ABI family, so shipping GIL-enabled 3.11+ (`cp311-abi3`), free-threaded 3.14 (`cp314-cp314t`), and 3.15+ (assumed tagged `cp315-abi3.abi3t`) would require separate wheel builds (**Follow-up 12**).
4. **Host `duckdb` Python package on free-threaded CPython:** At `duckdb` `2.0.1`, PyPI ships **zero** `cp313t`/`cp314t` wheels, PR `duckdb-python#110` removed the experimental `3.14t` workflow, and `docs/2.0/clients/python/overview.md` explicitly states:

Source: https://raw.githubusercontent.com/duckdb/duckdb-web/abe8ff78d5d4f9f26c48188f4ad0c62dec08b569/docs/2.0/clients/python/overview.md
> **Python version:**
> DuckDB requires Python 3.11 or newer. Free-threaded builds of CPython are not supported.

**PEP 489 multi-phase initialization (`https://raw.githubusercontent.com/python/peps/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0489.rst`):** It addresses one extension module initialized more than once (for example in sub-interpreters) through per-module C state. **No statement found** there on dynamic-linker symbol isolation between two distinct extension modules carrying copies of a native library.

**Inferred:** Under free-threaded CPython, (a) `abi3` and `abi3t` are separate ABIs: a `cp311-abi3` wheel does not cover free-threaded CPython at 3.14 or at 3.15, and `abi3t` is a further stable ABI, from 3.15, that PyO3 `v0.30.1` and maturin `v1.16.0` support; (b) a wheel-matrix cost appears if free-threaded wheels are added alongside `cp311-abi3` (multiplying large bundled wheels if DuckDB were bundled — see Section 5); and (c) as long as `duckdb` 2.0.1 does not support free-threaded CPython, a free-threaded Python host cannot load official `duckdb` 2.0.1 wheels at all.

---

## 5. Costs

### 5.1 Toolchain and build requirements (`Stated`)

If DuckDB were built or linked via `libduckdb-sys` `v1.20001.0` or DuckDB `v2.0.1` CMake:
- **Rust MSRV:** `duckdb-rs` `v1.20001.0` sets Rust edition `2024` and `rust-version = "1.88"`.
- **C++ compiler (for `bundled` or from-source builds):** DuckDB 2.0 raised its minimum standard from C++11 to **C++17** (`-std=c++17`; GCC, Clang, or Apple Clang). Cross-compiling `bundled` requires a working C++17 cross-compiler for each target (not covered by `duckdb-rs` CI; `README.md`). Release builds in DuckDB 2.0 switched to Clang by default on Linux and macOS.
- **CMake and Ninja (for `bundled-cmake` or direct DuckDB builds):** CMake `3.14...3.29`, optional Ninja (recommended, though DuckDB's build docs warn Ninja parallelization can OOM resource-limited systems such as Alpine Linux), and at least 25 GB disk space for `debug` builds. `bundled-cmake` also requires a git checkout with `duckdb-sources` (excluded from crates.io) and rejects Linux musl.
- **Network access at build time:** Default `libduckdb-sys` (`download-lib`) downloads a prebuilt archive over HTTPS at build time (**Inferred** from `build_linked.rs` and the Section 5.2 asset sizes: 24.86–38.87 MiB for the decision 0007 targets it covers at this pin, which are glibc `x86_64`/`aarch64` and the macOS universal archive) and pulls `ureq`/`rustls` into build-dependencies unless `default-features = false` is set. **Inferred** (`build.rs`, `build_linked.rs`): an offline build of the default mode would need network access when no downloaded library is cached; `bundled`, `DUCKDB_LIB_DIR` or `DUCKDB_DOWNLOAD_LIB=0` (with a library supplied some other way) takes a path that does not download. The `ureq`/`rustls` build-dependencies are a separate matter: they still have to be resolved and compiled while `download-lib` is enabled. Enabling `httpfs` via `bundled-cmake` requires `cmake`, `pkg-config`, `libcurl` and OpenSSL dev headers (note `deny.toml` bans `openssl-sys`), plus network access at CMake configure time.
- **No `libclang` needed by default:** `libduckdb-sys` ships pregenerated Rust bindings; `libclang` is required only when opting into `buildtime_bindgen`.

### 5.2 Artifact sizes (registry metadata for upstream packages)

All numbers below are **registry metadata for each named package's own published artifact**, fetched 2026-12-04 or 2026-12-05 UTC. None measures a Transect crate, binary, or wheel (**Follow-up 13**).

#### `crates.io` `.crate` source archive sizes (read 2026-12-04 / 2026-12-05 UTC, unpinnable)

| Crate | Version | `crate_size` (bytes) | `crate_size` (MiB, `Inferred`) | `rust_version` | Endpoint |
| --- | --- | ---: | ---: | --- | --- |
| `libduckdb-sys` | `1.20001.0` | 9,216,953 | 8.79 | `1.88` | `https://crates.io/api/v1/crates/libduckdb-sys` |
| `libduckdb-sys` | `1.20000.0` | 8,116,978 | 7.74 | `1.88` | `https://crates.io/api/v1/crates/libduckdb-sys` |
| `libduckdb-sys` | `1.10506.1` | 6,212,896 | 5.93 | `1.88` | `https://crates.io/api/v1/crates/libduckdb-sys` |
| `duckdb` | `1.20001.0` | 241,303 | 0.23 | `1.88` | `https://crates.io/api/v1/crates/duckdb` |
| `openssl-src` (ref.) | `400.0.3+4.0.4` | 7,173,632 | 6.84 | (none) | `https://crates.io/api/v1/crates/openssl-src/400.0.3%2B4.0.4` |
| `libsqlite3-sys` (ref.) | `0.40.0` | 2,759,453 | 2.63 | `1.88.0` | `https://crates.io/api/v1/crates/libsqlite3-sys/0.40.0` |
| `libgit2-sys` (ref.) | `0.18.8+1.9.7` | 1,961,890 | 1.87 | (none) | `https://crates.io/api/v1/crates/libgit2-sys/0.18.8%2B1.9.7` |
| `libz-sys` (ref.) | `1.1.33` | 890,042 | 0.85 | (none) | `https://crates.io/api/v1/crates/libz-sys/1.1.33` |
| `zstd-sys` (ref.) | `2.2.0+zstd.1.6.0` | 809,185 | 0.77 | `1.64` | `https://crates.io/api/v1/crates/zstd-sys/2.2.0%2Bzstd.1.6.0` |

Note (`Stated`): `crates/libduckdb-sys/duckdb.tar.gz` at `v1.20001.0` is 8,932,991 bytes (8.52 MiB) compressed (GitHub contents API), approaching crates.io's 10 MiB upload ceiling (`CRATES_IO_MAX_UPLOAD_SIZE = 10 * 1024 * 1024` in `scripts/upgrade.py`). Unpacked size is unmeasured (**Follow-up 14**).

#### DuckDB `v2.0.1` GitHub release library archive sizes (`repos/duckdb/duckdb/releases/tags/v2.0.1`, published 2026-11-20, read 2026-12-04 UTC, unpinnable)

| Target | Shared-lib archive (`duckdb-shared-libs-*.tar.gz`) | Size (bytes / MiB) | Static-lib archive (`duckdb-static-libs-*.tar.gz`) | Size (bytes / MiB) |
| --- | --- | ---: | --- | ---: |
| Linux glibc `x86_64` | `duckdb-shared-libs-linux-amd64.tar.gz` | 28,207,066 (26.90) | `duckdb-static-libs-linux-amd64.tar.gz` | 34,098,966 (32.52) |
| Linux glibc `aarch64` | `duckdb-shared-libs-linux-arm64.tar.gz` | 26,068,127 (24.86) | `duckdb-static-libs-linux-arm64.tar.gz` | 30,688,541 (29.27) |
| Linux musl `x86_64` | `duckdb-shared-libs-linux-amd64-musl.tar.gz` | 26,525,570 (25.30) | `duckdb-static-libs-linux-amd64-musl.tar.gz` | 36,462,104 (34.77) |
| Linux musl `aarch64` | `duckdb-shared-libs-linux-arm64-musl.tar.gz` | 24,402,941 (23.27) | `duckdb-static-libs-linux-arm64-musl.tar.gz` | 34,581,455 (32.98) |
| macOS `x86_64` | `duckdb-shared-libs-osx-amd64.tar.gz` | 21,632,950 (20.63) | `duckdb-static-libs-osx-amd64.tar.gz` | 30,459,088 (29.05) |
| macOS `arm64` | `duckdb-shared-libs-osx-arm64.tar.gz` | 19,317,344 (18.42) | `duckdb-static-libs-osx-arm64.tar.gz` | 28,854,121 (27.52) |
| macOS `universal` | `duckdb-shared-libs-osx-universal.tar.gz` | 40,760,294 (38.87) | *(none)* | — |

In `duckdb-go-bindings#116` (`mlafeldt`, `MEMBER`), uncompressed `libduckdb_static.a` at v2.0.0 was stated as **126–130 MB** on Linux and Windows (exceeding GitHub's 100 MB per-file limit).

#### PyPI wheel sizes of `duckdb` `2.0.1` and Python comparables (registry metadata, read 2026-12-04 UTC, unpinnable)

| Package (pin) | PyPI endpoint | Wheel count | `manylinux` x86_64 wheel (MiB) | `musllinux` x86_64 wheel (MiB) | macOS arm64 / universal2 wheel (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| `duckdb` (`2.0.1`) | `https://pypi.org/pypi/duckdb/2.0.1/json` | 14 (+1 sdist, 16.21 MiB) | `cp312-abi3-manylinux_2_28` — 23.79 (`aarch64`: 21.18) | *(none)* | `arm64`: 17.21; `x86_64`: 19.30; `universal2`: 36.23 |
| `pyarrow` (`26.0.1`) | `https://pypi.org/pypi/pyarrow/26.0.1/json` | 49 | 52.47 | 55.89 | 35.60 (`arm64`) |
| `scipy-openblas64` (`0.3.34.481.6`) | `https://pypi.org/pypi/scipy-openblas64/0.3.34.481.6/json` | 13 | 7.39 | 7.60 | 5.36 (`arm64`) |
| `grpcio` (`1.86.0`) | `https://pypi.org/pypi/grpcio/1.86.0/json` | 60 | 7.07 | 7.94 | 11.99 (`universal2`) |
| `lxml` (`6.2.1`) | `https://pypi.org/pypi/lxml/6.2.1/json` | 163 | 4.85 | 5.05 | 8.37 (`universal2`) |
| `h5py` (`3.16.0`) | `https://pypi.org/pypi/h5py/3.16.0/json` | 47 | 4.79 | 4.80 | 2.94 (`arm64`) |
| `cryptography` (`51.0.1`) | `https://pypi.org/pypi/cryptography/51.0.1/json` | 61 | 4.66 | 4.96 | 3.85 (`arm64`) |
| `psycopg2-binary` (`2.9.13`) | `https://pypi.org/pypi/psycopg2-binary/2.9.13/json` | 66 | 4.08 | 3.20 | 3.64 (`arm64`) |
| `apsw` (`3.54.1.0`) | `https://pypi.org/pypi/apsw/3.54.1.0/json` | 94 | 3.56 | 3.58 | 2.99 (`arm64`) |
| `mpi4py` (`4.1.2`) | `https://pypi.org/pypi/mpi4py/4.1.2/json` | 50 | 1.27 | *(none)* | 1.24 (`arm64`) |

### 5.3 Build times (`Stated` reports and gaps)

No primary documentation of `duckdb` `v2.0.1` or `duckdb-rs` `v1.20001.0` states an official clean release compile time. The few statements found in upstream threads and scripts:
- `mlafeldt` (`MEMBER`, `duckdb-rs#70`, 2025-08-08): `"compiling DuckDB takes a bit over a minute on my M1 Pro"` for `cargo build --timings -F bundled`, while noting `"bundled mode isn't ideal"`.
- `Itz-Agasta` (`NONE`, `duckdb-rs#919`, 2026-10-24): reported a `"~10 min C++ build"` on `libduckdb-sys 1.20000.0` whenever `OUT_DIR` hashes caused `sccache` misses (fixed in `1.20001.0` via content-hashed unpack dirs). Note that `release-pypi.yml` in this repository states builds never use `sccache`.
- `duckdb-r` `configure` (`v2.0.1`): compiling the ~1,700 vendored `.cpp` files takes `"minutes"` (`DUCKDB_R_USE_SYSTEM_LIB=1` shrinks it `"from minutes to seconds"`).
- `duckdb-rs` CI (`.github/workflows/rust.yaml`): comments `# Slow bundled C++ build; only start once the fast linked-mode tests pass.`

Actual clean and cached build times, peak RAM, and compiled binary/wheel sizes on decision 0007's six targets (and on `release-pypi.yml`'s 45-minute job timeout) are unmeasured (**Follow-up 13**).

---

## 6. Comparables

Every comparable below includes What it does, The stated why (with speaker and role, or "No stated rationale found" with where was looked), The constraints behind the choice, Costs and dissent, and Fit (applying `CONTEXT.md`'s rule: a comparable justifies only with an author-stated reason that fits this client with no `Inferred` step; otherwise it informs). Comparables that chose otherwise (sharing the host's copy, accepting the conflict, or refusing duplicates at runtime) are grouped in Section 6.4.

### 6.1 Python packages isolating or separating bundled native libraries

#### C1. NumPy and SciPy's OpenBLAS (`MacPython/openblas-libs` `v0.3.29.0.0`; `numpy` `v2.5.5`; `scipy-openblas64` `0.3.34.481.6`)

- **What it does (`Stated`, read 2026-12-04 UTC):** Builds OpenBLAS into `scipy-openblas32` and `scipy-openblas64` wheels with every exported BLAS/LAPACK symbol renamed via `SYMBOLPREFIX=scipy_` (plus `SYMBOLSUFFIX=64_` for ILP64) and `LIBNAMEPREFIX=scipy_`. `numpy/meson.build` probes `scipy-openblas` via `pkg-config` first.

Source: https://raw.githubusercontent.com/MacPython/openblas-libs/v0.3.29.0.0/tools/build_steps.sh
>     interface_flags="$interface_flags SYMBOLPREFIX=scipy_ LIBNAMEPREFIX=scipy_ FIXED_LIBNAME=1"

- **The stated why (`Stated`):** Matti Picus (`mattip`, `COLLABORATOR` on `openblas-libs`, `MEMBER` on `numpy`) added `SYMBOLPREFIX=scipy` in PR `MacPython/openblas-libs#125` specifically to prevent clashes with other BLAS/OpenBLAS copies in the same process, after noting on PR `#87` that `dlopen` is exposed to global-namespace preemption when another package loads BLAS symbols first. Ralf Gommers (`rgommers`, `COLLABORATOR`) noted on `#86` that sharing one OpenBLAS wheel also saves wheel space and avoids running two OpenBLAS copies in one process.

Source: https://github.com/MacPython/openblas-libs/pull/125
> It turns out we need to add a symbol prefix in order to use the wheels, otherwise there are clashes with other builds of OpenBLAS and/or other BLAS implementations. This adds a `SYMBOLPREFIX=scipy` to these builds.

- **The constraints behind the choice (`Stated`):** NumPy and SciPy ship self-contained wheels (bundling `gfortran` support libraries) across `manylinux`, `musllinux`, macOS, and Windows that must coexist with user environments loading MKL, Accelerate, BLIS, FlexiBLAS, or another wheel's OpenBLAS. OpenBLAS's build system natively supports `SYMBOLPREFIX`/`SYMBOLSUFFIX`.
- **Costs and dissent (`Stated`):** `rgommers` initially opposed symbol prefixing (`#87#issuecomment-1683504819`: `"changing the actual symbol names in the shared library would be difficult to deal with"`). Both `rgommers` and `mattip` documented that PyPI's static metadata model blocked shipping `scipy-openblas` as a shared runtime wheel dependency (`numpy#24857`), and `rgommers` called putting non-Python libraries in PyPI wheels `"a last resort"`. `scipy-openblas64` alone is 7.39 MiB on `manylinux` x86_64.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and applying this pattern to DuckDB rests on `Inferred` steps). OpenBLAS's stated reason (`SYMBOLPREFIX=scipy_` preventing global-namespace clashes across wheels on `manylinux`, `musllinux`, and macOS) parallels Wish 2 for a Python host that has imported `duckdb`. However, OpenBLAS is a C/Fortran library with native `SYMBOLPREFIX` build support and no on-disk database locking; DuckDB `v2.0.1` is a C++17 library with no build-time symbol-prefix or namespace-renaming option; and `scipy-openblas` ships `py3-none` platform wheels (registry metadata), serving Python wheels rather than a dual Python `abi3` + Rust `rlib` client library subject to Cargo `links` unification.

#### C2. APSW (`rogerbinns/apsw` `3.54.1.0`)

- **What it does (`Stated`, read 2026-12-04 UTC):** PyPI wheels `#include "sqlite3.c"` directly into `src/apsw.c` with `#define SQLITE_API static` and `#define SQLITE_EXTERN static` (outside `SQLITE_DEBUG`), making every SQLite symbol file-local inside the extension module. OS distributions can separately build against system `libsqlite3` (`--use-system-sqlite-config`).

Source: https://raw.githubusercontent.com/rogerbinns/apsw/3.54.1.0/src/apsw.c
> #ifndef SQLITE_DEBUG
> #define SQLITE_API static
> #define SQLITE_EXTERN static
> #endif
>
> #include "sqlite3.c"

- **The stated why (`Stated`):** Author and maintainer Roger Binns (`doc/install.rst`, `doc/pysqlite.rst`) states static private embedding delivers the latest SQLite without being affected by or interfering with system SQLite or other libraries (such as macOS Core Data) in the same process:

Source: https://raw.githubusercontent.com/rogerbinns/apsw/3.54.1.0/doc/install.rst
>   This means other modules and libraries will continue using
>   whatever SQLite they would have before.  For example `Core Data
>   <https://developer.apple.com/documentation/coredata>`__ on MacOS
>   uses SQLite, but will not know of or be affected by the SQLite
>   inside APSW.

- **The constraints behind the choice (`Stated`):** APSW mirrors every SQLite release directly and relies on upstream SQLite shipping a single-file C amalgamation (`sqlite3.c`) with configurable `SQLITE_API` storage-class macros.
- **Costs and dissent (`Stated`):** Symbol privacy does not isolate OS-level file locking: `doc/pysqlite.rst` warns that on non-Windows platforms it is `"not safe"` to open the **same** database file in two SQLite libraries in one process (citing SQLite `howtocorrupt.html`, C10). A parallel concern was raised on `h5py/h5py#2184` by maintainers Thomas Kluyver (`takluyver`, `MEMBER`) and Thomas Caswell (`tacaswell`, `MEMBER`) regarding `delvewheel` DLL mangling: isolating two copies of a file-backed engine may turn import-time errors into `"rare and subtle run-time file-corruption errors"` if both access the same file. APSW also had to rename internal symbols when SQLite's amalgamation added conflicting names (`doc/changes.rst`).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). Binns's stated reason (private static embedding so host/OS SQLite is unaffected) directly parallels Wish 2 for `transectpy`'s Python wheel across Linux and macOS. However, APSW relies on SQLite's single-file C amalgamation (`#include "sqlite3.c"` with `SQLITE_API static`), whereas DuckDB 2.0 removed its amalgamation and is a multi-object C++17 codebase with no single-TU `static` embedding; APSW ships per-CPython-version wheels, not `abi3` (registry metadata); APSW has no Rust library host (`rlib`) facing Cargo `links` or single-binary static linking; and APSW's POSIX lock warning applies when two copies open the *same* database file, whereas this client's local databases are private to the client unless a host opens them (**Follow-up 9**).

#### C3. `cryptography` (`pyca/cryptography` `51.0.1`)

- **What it does (`Stated`, read 2026-12-04 UTC):** A Rust/PyO3 `abi3` extension (`cp311-abi3` plus free-threaded `cp314t` and `cp315-abi3.abi3t`) that statically links OpenSSL (`OPENSSL_STATIC=1`) across `manylinux`, `musllinux`, macOS, and Windows wheels (its PyPI registry metadata lists only `arm64` macOS wheels). For source builds against a custom shared OpenSSL on Linux, `docs/installation.rst` instructs building OpenSSL with `-Wl,-Bsymbolic-functions -fPIC shared`.

Source: https://raw.githubusercontent.com/pyca/cryptography/51.0.1/docs/installation.rst
> Cryptography ships statically-linked wheels for macOS, Windows, and Linux (via
> ``manylinux`` and ``musllinux``). This allows compatible environments to use
> the most recent OpenSSL, regardless of what is shipped by default on those
> platforms.

- **The stated why (`Stated`):** `cryptography` originally shipped Linux wheels dynamically bundling `auditwheel`-renamed `libssl`/`libcrypto` (`libssl-abb4988e.so.1.1`). That crashed under uWSGI (`pyca/cryptography#3804`): Nathaniel J. Smith (`njsmith`, `CONTRIBUTOR`) diagnosed that because `uwsgi` had `DT_NEEDED: libcrypto.so.1.0.0`, ELF's global-before-local lookup preempted the `RTLD_LOCAL` vendored `.so` despite `auditwheel`'s unique filename. Alex Gaynor (`alex`, `MEMBER`) endorsed static linking and Paul Kehrer (`reaperhulk`, `MEMBER`) implemented it in PR `#3811`:

Source: https://github.com/pyca/cryptography/issues/3804#issuecomment-317401627
> Option 1: right now, auditwheel tries to avoid this kind of problem by patching vendored libraries to have unique names. This works great until someone clobbers is by jamming stuff into the global symbol namespace like this.

Source: https://github.com/pyca/cryptography/issues/3804#issuecomment-317559589
> I am pro-us-using-static-linking since that will resolve this consistently.

- **The constraints behind the choice (`Stated`):** Must ship modern OpenSSL 3.x on older LTS distros whose system OpenSSL is already loaded by CPython's `ssl` module or host servers like `uwsgi`.
- **Costs and dissent (`Stated`):** `njsmith` noted static linking was a per-project build hack rather than a general `manylinux` solution (`#3804#issuecomment-317547399`); distro/source dynamic builds still hit cross-library OpenSSL error-stack pollution (`InternalError`, `docs/faq.rst`); and macOS 15's `ld_prime` required adding `-Wl,-headerpad_max_install_names` (`src/rust/build.rs`).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). `cryptography` is the closest wheel-packaging match to `transectpy`: a Rust/PyO3 `cp311-abi3` extension shipping across `manylinux`, `musllinux`, and macOS (with separate `cp314t` and `cp315-abi3.abi3t` builds), and its stated why (`#3804`: on a Linux host whose `uwsgi` executable made the system OpenSSL globally visible, it preempted symbols meant for the `auditwheel`-renamed copy, and maintainers moved to static linking) bears on Meaning 1 vs Meaning 2 for Linux Python hosts. The current Rust/PyO3 `cdylib` packaging is a separate fact, and neither establishes the result for DuckDB on any target. Key differences: per its PyPI registry metadata, every `51.0.1` macOS wheel is `macosx_11_0_arm64` (no `x86_64` or `universal2`), so it covers five of decision 0007's six targets; OpenSSL is C (no C++ `libstdc++` grafting on `musllinux`, no `STB_GNU_UNIQUE` template statics, no GNU-toolchain C++ RTTI/exception matching, no `N_WEAK_DEF` C++ vtables); OpenSSL is not a stateful database engine with loadable extensions or `~/.duckdb/` writes; and `cryptography` is not also a Rust library crate (`transect`) linked into a Rust host that may depend on the same `-sys` crate.

#### C4. `grpcio` (`grpc/grpc` `v1.86.0`)

- **What it does (`Stated`, read 2026-12-04 UTC):** Statically compiles/links gRPC core, BoringSSL, c-ares, zlib, and abseil into `grpc._cython.cygrpc`, compiling with `-fvisibility=hidden` and restricting linker exports strictly to `PyInit_cygrpc` via `-Wl,--version-script=".../cygrpc_exports.lds"` on Linux and `-Wl,-exported_symbol,_PyInit_cygrpc` on macOS (`setup.py` does **not** use `BORINGSSL_PREFIX`).

Source: https://raw.githubusercontent.com/grpc/grpc/v1.86.0/src/python/grpcio/cygrpc_exports.lds
> {
>     global: PyInit_cygrpc;
>     local: *;
> };

- **The stated why (`Stated`):** In `grpc#42434`, `#42325`, and commit `ac34a69d86`, `mehrdada` (`CONTRIBUTOR`, integrated into `grpc/grpc`) stated that compiler `-fvisibility=hidden` alone failed to hide symbols from prebuilt static archives, leaking 431 symbols (including `c-ares` internals) into the `1.80.0` manylinux wheel:

Source: https://github.com/grpc/grpc/commit/ac34a69d867b54ec98026e2cbdcc82f07ba4717f
> The `cygrpc` extension module statically links gRPC core, BoringSSL, c-ares, zlib, and abseil. Although the C/C++ sources are compiled with -fvisibility=hidden, the pre-built static libraries were not, so their symbols leak into the final .so as dynamic exports.

Source: https://github.com/grpc/grpc/commit/ac34a69d867b54ec98026e2cbdcc82f07ba4717f
> On Linux (1.80.0 manylinux wheel), `cygrpc.so` exports 431 symbols including c-ares internals. This causes problems when grpcio is loaded alongside other native extensions that bundle their own copies of the same libraries — symbol interposition can lead to crashes, silent corruption, or version mismatches.

- **The constraints behind the choice (`Stated` and `Inferred`):** `Stated`: the extension statically links its C/C++ libraries, and the intended exports are `PyInit_cygrpc` alone. `Inferred`: this assumes no downstream native consumer of `cygrpc.so`'s other symbols; no statement of that was found in the saved commit, PR or issue.
- **Costs and dissent (`Stated`):** Demonstrates that `-fvisibility=hidden` does not cover prebuilt `.a` archives without a linker export allowlist on both ELF and Mach-O. No opposing comments were found on `#42325` or `#42434`.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). `mehrdada`'s stated why (`ac34a69d86`: compiler `-fvisibility=hidden` failed to hide symbols from prebuilt static archives, requiring a linker export allowlist on both ELF and Mach-O) directly parallels `rustc` `cdylib`'s `--version-script` and `-exported_symbols_list` for a C++ library whose `.a` archive is built with default visibility. The transfer to the six targets' wheels assumes that nothing consumes native symbols from `transectpy`'s module, which is not established for DuckDB loadable extensions (Section 2.1, **Follow-up 10**). However, `grpcio` ships per-CPython-version wheels, not `abi3` (registry metadata), has no Rust library host (`rlib`), embeds a networking stack rather than a database engine with loadable extensions and file locks, and a linker export list alone does not establish `STB_GNU_UNIQUE` or GNU-toolchain C++ RTTI/exception behavior across two DuckDB copies (**Follow-ups 2, 5**).

#### C5. `lxml` (`lxml-6.2.1`) and `python-xmlsec` (`1.3.18`)

- **What it does (`Stated`, read 2026-12-04 UTC):** `lxml` wheels statically link `libxml2`/`libxslt` (`https://raw.githubusercontent.com/lxml/lxml/lxml-6.2.1/doc/FAQ.txt`). `python-xmlsec` wraps `libxmlsec1` and exchanges raw `libxml2` `xmlNodePtr` pointers with `lxml.etree`, checking `lxml.etree.LIBXML_VERSION` at import time and failing with `lxml & xmlsec libxml2 library version mismatch` when the major or minor versions differ (`src/lxml.c`).

Source: https://raw.githubusercontent.com/lxml/lxml/lxml-6.2.1/doc/FAQ.txt
> The binary wheels of
> lxml statically include a (usually recent) version of libxml2, whereas
> xmlsec often depends on the systemwide installed libraries.

Source: https://raw.githubusercontent.com/xmlsec/python-xmlsec/1.3.18/src/lxml.c
>     if (PyXmlSec_CheckLxmlLibraryVersion() < 0) {
>         PyXmlSec_SetLastError("lxml & xmlsec libxml2 library version mismatch");
>         return -1;
>     }

- **The stated why (`Stated`):** `lxml` (`doc/build.txt`, `doc/FAQ.txt`) adopted static builds because OS-provided `libxml2`/`libxslt` were outdated and macOS's loader resolved system libraries ahead of alternative installs, causing undebuggable crashes. The `python-xmlsec` source comment (`src/lxml.c`) gives the guard's reason: trees pass between the two libraries, and differing versions risk segfaults that are hard to debug. In `https://github.com/xmlsec/python-xmlsec/issues/356`, `mxamin` (`COLLABORATOR`) also names allocator mismatches and memory corruption in proposing serialized exchange.

Source: https://raw.githubusercontent.com/lxml/lxml/lxml-6.2.1/doc/build.txt
> Alternative distributions
> (like macports) install their libraries in addition to the system
> libraries, but the compiler and the runtime loader on MacOS still see
> the system libraries before the new libraries.  This can lead to
> undebuggable crashes where the newer library seems to be loaded but
> the older system library is used.

- **The constraints behind the choice (`Stated`):** `lxml` exposes a C API passing internal `libxml2` pointers to third-party extensions while also bundling `libxml2` statically in wheels.
- **Costs and dissent (`Stated`):** Both projects warn users not to mix wheel-built `lxml` with source-built `xmlsec` (and warn of uWSGI preloading system `libxml2`, `https://raw.githubusercontent.com/xmlsec/python-xmlsec/1.3.18/README.md`). In `https://github.com/xmlsec/python-xmlsec/issues/356`, `mxamin` (`COLLABORATOR`) and `lxml` maintainer Stefan Behnel (`scoder`, `CONTRIBUTOR`, `https://github.com/xmlsec/python-xmlsec/issues/356#issuecomment-3060831910`) discussed replacing raw pointer sharing with serialized Canonical XML (`bytes`).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). `lxml`'s stated why illustrates macOS system-library shadowing for dynamic installs, and `python-xmlsec` rejects initialization on a `libxml2` major or minor mismatch with `lxml`, a guard its source explains by the trees passed between them. Key differences: the specification's text names no native engine object exchanged with a host's `duckdb` module; `lxml` ships per-version wheels, not `abi3` (registry metadata); `libxml2` is C rather than C++17; and neither project covers `musllinux` C++ runtime grafting or a Rust library crate host.

#### C6. `pyarrow` and the Arrow C Data Interface (`apache-arrow-26.0.1`)

- **What it does (`Stated`, read 2026-12-04 UTC):** `pyarrow` bundles shared Arrow C++ libraries inside `pyarrow/` (`get_library_dirs()`, `create_library_symlinks()`, `https://raw.githubusercontent.com/apache/arrow/apache-arrow-26.0.1/docs/source/python/integration/extending.rst`) so other C++ extensions can link them, and applies a Linux linker version script (`cpp/src/arrow/symbols.map`, `local: *;`) to hide statically linked third-party dependencies (such as Protobuf) while keeping `arrow::*` and `opentelemetry::*` exported. Separately, the **Arrow C Data Interface** defines a small set of ABI-stable C structs copied into each project's source for zero-copy in-process exchange without linking `libarrow`.

Source: https://raw.githubusercontent.com/apache/arrow/apache-arrow-26.0.1/cpp/src/arrow/symbols.map
>   # Symbols marked as 'local' are not exported by the DSO and thus may not
>   # be used by client applications.  Everything except the above falls here.
>   # This ensures we hide symbols of static dependencies.
>   local:
>     *;

Source: https://raw.githubusercontent.com/apache/arrow/apache-arrow-26.0.1/docs/source/format/CDataInterface.rst
> * Allow zero-copy sharing of Arrow data between independent runtimes
>   and components running in the same process.

Source: https://raw.githubusercontent.com/apache/arrow/apache-arrow-26.0.1/docs/source/format/CDataInterface.rst
> * Enable integration without an explicit dependency (either at compile-time
>   or runtime) on the Arrow software project.

- **The stated why (`Stated`):** `CDataInterface.rst` states the C Data Interface avoids forcing independent runtimes in one process to link one evolving C++ library. `cpp/src/arrow/symbols.map` states `local: *;` hides static third-party dependencies, while OpenTelemetry symbols stay exported because hiding them breaks span linking across `libarrow` and `libarrow_dataset`.
- **The constraints behind the choice (`Stated`):** `pyarrow` acts both as a wheel with bundled C++ dependencies and as a shared C++ platform for other extensions.
- **Costs and dissent (`Stated`):** (1) Linking against `pyarrow`'s bundled shared libs requires a matching C++ toolchain (`gcc-toolset-12`) or risks runtime segfaults (`extending.rst`); (2) because `https://raw.githubusercontent.com/apache/arrow/apache-arrow-26.0.1/cpp/CMakeLists.txt` skips `--version-script` on macOS, macOS wheels leaked static Protobuf symbols and collided with `tink` (`https://github.com/apache/arrow/issues/40088#issuecomment-3195460679`, confirmed by `kou`, `MEMBER`, and `pitrou`, `MEMBER`, `#issuecomment-3194463597`); (3) wheel sizes reach 52.47 MiB (`manylinux`) and 55.89 MiB (`musllinux`).

Source: https://github.com/apache/arrow/issues/40088#issuecomment-3195460679
> We need to find an alternative symbol visibility configuration mechanism on macOS.

- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). Three aspects bear on this client: `symbols.map` (`local: *;`) plus `arrow#40088` show the consequence of hiding static C++ dependencies on Linux while omitting an export allowlist on macOS (compare `rustc` `cdylib`'s `-exported_symbols_list`, **Follow-up 5**); `pyarrow`'s 52–56 MiB `manylinux`/`musllinux` wheels illustrate large bundled C++ wheel scale across Linux targets; and the Arrow C Data Interface's stated reason shows an ABI-stable boundary where independent in-process runtimes avoid sharing one C++ library. Key differences: `pyarrow` intentionally exports `arrow::*` as a shared C++ platform (unlike Transect's private client internals), does not ship `abi3` wheels for a 3.11 floor, and has no Rust library crate host subject to Cargo `links`.

### 6.2 Rust `-sys` crates and SQLite's two-copy documentation

#### C7. `rusqlite` / `libsqlite3-sys` (`v0.43.0` / `0.40.0`) and `sqlx` (`v0.9.1`)

- **What it does (`Stated`, read 2026-12-04 UTC):** `libsqlite3-sys` declares `links = "sqlite3"` (`https://raw.githubusercontent.com/rusqlite/rusqlite/v0.43.0/libsqlite3-sys/Cargo.toml`), links system SQLite by default, and offers opt-in `bundled` (compiling SQLite 3.54.1 via `cc` with no `-fvisibility=hidden` or `SQLITE_API` override in `https://raw.githubusercontent.com/rusqlite/rusqlite/v0.43.0/libsqlite3-sys/build.rs`). `rusqlite` pins `0.40.0`; `sqlx-sqlite` `0.9.1` uses a range `>=0.30.1, <0.41.0` (`https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.1/sqlx-sqlite/Cargo.toml`) and enables `bundled` under `sqlite` (with `sqlite-unbundled` for system SQLite).

Source: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.1/sqlx-sqlite/Cargo.toml
> [dependencies.libsqlite3-sys]
> # See `sqlx-sqlite/src/lib.rs` for details.
> version = ">=0.30.1, <0.41.0"

- **The stated why (`Stated`):** `rusqlite` `README.md` states `bundled` avoids missing or old system SQLite, while keeping it non-default because generic libraries should not force `bundled` onto downstream applications. `sqlx-sqlite/src/lib.rs` and `https://github.com/transact-rs/sqlx/pull/3928` (`abonander`, `COLLABORATOR`) state `sqlx` moved to a version range in `0.9.0` (following Diesel) so Cargo can unify `libsqlite3-sys` with `rusqlite` under `links = "sqlite3"`. No maintainer rationale was found for omitting `-fvisibility=hidden` in `libsqlite3-sys/build.rs` (checked `README.md`, `build.rs`, `rusqlite#915`, `#1329`, `#1605`).

Source: https://raw.githubusercontent.com/rusqlite/rusqlite/v0.43.0/README.md
> # That said, it's not ideal for all scenarios and in particular, generic
> # libraries built around `rusqlite` should probably not enable it, which
> # is why it is not a default feature -- it could become hard to disable.

Source: https://raw.githubusercontent.com/transact-rs/sqlx/v0.9.1/sqlx-sqlite/src/lib.rs
> //! As of SQLx 0.9.0, the version of `libsqlite3-sys` is now a range instead of any specific version.
> //! See the `Cargo.toml` of the `sqlx-sqlite` crate for the current version range.
> //!
> //! If you are using `rusqlite` or any other crate that indirectly depends on `libsqlite3-sys`,
> //! this should allow Cargo to select a compatible version.

- **The constraints behind the choice (`Stated`):** Cargo's `links = "sqlite3"` allows at most one `libsqlite3-sys` in one dependency graph, and Cargo features are additive.
- **Costs and dissent (`Stated`, read 2026-12-05 UTC):** Three failures appear in upstream threads: (1) Cargo `links` conflicts whenever `sqlx`'s upper bound lags `rusqlite` (`https://github.com/transact-rs/sqlx/pull/4525`); (2) refusal to backport relaxed ranges to older `sqlx` minors (`https://github.com/transact-rs/sqlx/issues/4241#issuecomment-4511243416`, `abonander`, `COLLABORATOR`) and blocked security updates (`https://github.com/transact-rs/sqlx/issues/4516`), plus feature collisions between `sqlcipher` and `sqlite` (`https://github.com/rusqlite/rusqlite/issues/1605#issuecomment-2521171273`, `gwenn`, `COLLABORATOR`); (3) runtime ELF symbol interposition between an executable's `sqlite3_open_v2` and a separate `.so` compiling another SQLite version (`https://github.com/rusqlite/rusqlite/issues/1329`, still open).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision; no stated rationale was found for omitting `-fvisibility=hidden`; and transfer rests on `Inferred` steps). Directly mirrors the **Rust host** audience (`transect` -> `libtransect`): Cargo's `links` rule allows one package declaring `links = "sqlite3"` per dependency graph, and additive features change how that package is built, which is why `rusqlite` advises generic libraries against enabling `bundled` by default and `sqlx` widened its range to unify rather than carry a second copy. Key differences: SQLite is C with a long-stable ABI and widespread system packages (unlike DuckDB 2.0's C++17 ABI and rare system packages), and neither `rusqlite` nor `sqlx` ships a Python `abi3` wheel across decision 0007's six targets.

#### C8. `zstd-sys` (`zstd-sys-2.2.0` / `2.2.0+zstd.1.6.0`)

- **What it does (`Stated`, read 2026-12-04 UTC):** Declares `links = "zstd"`, builds bundled `zstd` statically by default, and hides all C symbols unless `ZSTD_SYS_NO_HIDE_SYMBOLS` is set (`-fvisibility=hidden`, `XXH_PRIVATE_API`, `ZSTDLIB_VISIBILITY=""`, `CMAKE_C_VISIBILITY_PRESET=hidden`, `ZSTD*_VISIBLE=hidden`).

Source: https://raw.githubusercontent.com/gyscos/zstd-rs/zstd-sys-2.2.0/zstd-safe/zstd-sys/build.rs
>     if hide_symbols() && !target_is_msvc() {
>         config.flag("-fvisibility=hidden");
>     }
>     config.define("XXH_PRIVATE_API", Some(""));
>     config.define("ZSTDLIB_VISIBILITY", Some(""));

- **The stated why (`Stated`):** Owner `gyscos` (`OWNER`, `https://github.com/gyscos/zstd-rs/issues/58#issuecomment-453568375`, `zstd-sys/Readme.md`, `build.rs`) hides bundled symbols specifically to coexist with another `libzstd` in the same binary/process, and sets `CMAKE_C_VISIBILITY_PRESET=hidden` because `ZSTD*_VISIBLE` macros cover only public API symbols and miss internal helpers and vendored `xxhash`:

Source: https://raw.githubusercontent.com/gyscos/zstd-rs/zstd-sys-2.2.0/zstd-safe/zstd-sys/Readme.md
> The bundled C library is built with its symbols hidden, so that a binary can
> link this crate and another copy of libzstd without the two clashing ([#58]).

- **The constraints behind the choice (`Stated` and `Inferred`):** `zstd` is a widely linked stateless compression library; its authors state that hiding lets a binary link this crate and another copy of libzstd (quoted above); a stateless library would have no OS-level file-lock state to split between copies (`Inferred`). How far hiding reaches within one link unit is not established here (Section 2.2, **Follow-up 6(d)**), and `zstd-rs#363` records a static-plus-DSO link that it broke.
- **Costs and dissent (`Stated`, read 2026-12-05 UTC):** Hiding symbols broke final linking on ELF when a platform DSO (`libbe.so` on Haiku, `https://github.com/gyscos/zstd-rs/issues/363`) dynamically referenced `ZSTD_compressStream` (`hidden symbol ... is referenced by DSO`), forcing `gyscos` (`OWNER`, `https://github.com/gyscos/zstd-rs/issues/363#issuecomment-5545490819`) to add `ZSTD_SYS_NO_HIDE_SYMBOLS=1` and note in `Readme.md` that the issue is not specific to Haiku.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). `gyscos`'s stated reason and `zstd-rs#363` directly bear on what `-fvisibility=hidden` in a Rust `-sys` crate can and cannot do: it does not bypass Cargo's `links` rule, does not resolve intra-link collisions between two static copies inside one ELF `bin` (Section 2.2), and can break final linking when a host `bin` also links a DSO referencing the same symbol (**Follow-up 11**). Key differences: `zstd` is a small, stateless C library with explicit visibility macros (`ZSTD*_VISIBLE`) and no file locking, loadable extensions, or C++ runtime; and `zstd-sys` does not ship Python `abi3` wheels across six targets.

#### C9. `libgit2-sys` (`libgit2-sys-0.18.8+1.9.7`)

- **What it does (`Stated`, read 2026-12-04 UTC):** Declares `links = "git2"` (`https://raw.githubusercontent.com/rust-lang/git2-rs/libgit2-sys-0.18.8+1.9.7/libgit2-sys/Cargo.toml`), probes `pkg-config` for a system `libgit2` in `1.9.7..1.10.0` first, and falls back to compiling vendored `libgit2` statically with `-fvisibility=hidden` when absent or when `vendored`/`zlib-ng-compat` is enabled (overridden by `LIBGIT2_NO_VENDOR=1`).

Source: https://raw.githubusercontent.com/rust-lang/git2-rs/libgit2-sys-0.18.8+1.9.7/README.md
> To be more precise, the vendored `libgit2` is linked statically if two
> conditions both hold:
>
> - The environment variable `LIBGIT2_NO_VENDOR=1` is **not** set
> - **and** either a) The Cargo feature `vendored-libgit2` is set or b) an
>   appropriate version of `libgit2` cannot be found on the system.

- **The stated why (`Stated`):** `libgit2-sys/build.rs` states `LIBGIT2_NO_VENDOR` exists specifically to counter Cargo's additive feature unification when a transitive crate enables `vendored`, and `Cargo.toml` warns library authors against enabling ABI-changing features by default. No stated rationale was found in `README.md`, `Cargo.toml`, or `build.rs` for `-fvisibility=hidden` or for system-first with vendored fallback.

Source: https://raw.githubusercontent.com/rust-lang/git2-rs/libgit2-sys-0.18.8+1.9.7/libgit2-sys/build.rs
>     // Specify `LIBGIT2_NO_VENDOR` to force to use system libgit2.
>     // Due to the additive nature of Cargo features, if some crate in the
>     // dependency graph activates `vendored` feature, there is no way to revert
>     // it back. This env var serves as a workaround for this purpose.

- **The constraints behind the choice (`Stated`):** `libgit2` breaks ABI across minor versions, so the `pkg-config` probe requires an exact minor match (`1.9.7..1.10.0`).
- **Costs and dissent (`Stated`):** Transitive native crates (`libz-sys`, optional `openssl-sys`, `libssh2-sys`) require disabling default features on `libz-sys` to permit downstream `zlib-ng-compat`.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision; no stated rationale was found for `-fvisibility=hidden` or system-first fallback; and transfer rests on `Inferred` steps). `build.rs`'s stated reason for `LIBGIT2_NO_VENDOR` directly illustrates how Cargo's additive features let a library crate force vendoring onto a Rust host unless overridden, while `links = "git2"` allows only one package declaring it per Cargo graph (a separately built plugin, or a dependency without that value, is outside the rule). Key differences: `libgit2` is a C library commonly available via `pkg-config` (unlike DuckDB `v2.0.1`), and `libgit2-sys` has no Python `abi3` wheel across six targets.

#### C10. SQLite ("How To Corrupt An SQLite Database File" and amalgamation macros, `Version 3.54.1`, docs unpinnable, read 2026-12-04 UTC; `tool/mksqlite3c.tcl` at `version-3.54.1`)

- **What it does and states (`Stated`):** Section 2.2 and Section 2.3 of `howtocorrupt.html` document that POSIX `close()` on any file descriptor cancels all POSIX advisory locks held by the process on that file; SQLite works around this with a process-global mutex-protected list of open files, which breaks when two copies of SQLite live in one application and open the same file:

Source: https://www.sqlite.org/howtocorrupt.html (line breaks collapsed)
> 2.3. Multiple copies of SQLite linked into the same application
> As pointed out in the previous section, SQLite takes steps to work around the quirks of POSIX advisory locking. Part of that work-around involves keeping a global list (mutex protected) of open SQLite database files. But, if multiple copies of SQLite are linked into the same application, then there will be multiple instances of this global list.

Source: https://www.sqlite.org/howtocorrupt.html (line breaks collapsed)
> Database connections opened using one copy of the SQLite library will be unaware of database connections opened using the other copy, and will be unable to work around the POSIX advisory locking quirks. A close() operation on one connection might unknowingly clear the locks on a different database connection, leading to database corruption.

  On linkage macros: `compile.html` documents `SQLITE_API` and `SQLITE_EXTERN`, but **neither** `SQLITE_PRIVATE` nor any symbol-renaming option. `tool/mksqlite3c.tcl` emits `# define SQLITE_PRIVATE static` for internal functions and `SQLITE_API` for public ones.
- **The stated why (`Stated`):** `amalgamation.html` states the amalgamation exists for single-file deployment and 5–10% compiler optimization, not for running two SQLite copies in one process; Section 2.3 recommends linking only one copy per application.
- **The constraints behind the choice (`Stated`):** Unix `fcntl` advisory locks are per-process, not per-file-descriptor; SQLite 3.51.0 added partial WAL-mode defenses while noting `"they are not a cure-all"`.
- **Costs and dissent (`Stated`):** Section 2.3 records production database corruption on Linux and macOS for a commercial vendor linking two SQLite copies; `amalgamation.html` notes larger binary size from inlining and 32,768-line debugger limits.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and applying SQLite's POSIX lock analysis to DuckDB's `LocalFileSystem` and `DBInstanceCache` is `Inferred`). Section 2.3 identifies a non-symbol hazard shared by POSIX `fcntl`-locking embedded databases on Linux and macOS regardless of symbol hiding. Key differences: DuckDB uses `DBInstanceCache`/`DatabaseFilePathManager` rather than SQLite's open-file list (**Follow-up 9**), and Transect's local databases are private to the client, so the hazard arises only if both copies access the same underlying file, by the same path or another. It would apply to a Python or a Rust host alike, whatever the Python ABI, when two copies in one process access the same underlying file. SQLite's single-file C amalgamation also has no equivalent in DuckDB 2.0.

### 6.3 Packages embedding DuckDB inside another host's process

#### C11. `pg_duckdb` (`duckdb/pg_duckdb` `v1.2.2`) and `pg_analytics` (`paradedb/pg_analytics` `v0.3.7`, archived)

- **What it does (`Stated`, read 2026-12-04 / 2026-12-05 UTC):** `pg_duckdb` embeds DuckDB `v2.0.1` inside a PostgreSQL backend shared object. Its `Makefile` defaults to dynamic `libduckdb` installed in `$(PG_LIB)` (`Release`), and offers `ReleaseStatic` / `ReleaseStaticSystem` statically linking `libduckdb_static.a` and `httpfs` while still passing `-DCXX_EXTRA=-fvisibility=default` to DuckDB's CMake build. `pg_analytics` (Rust + `pgrx`, now archived/discontinued) compiled a forked `duckdb-rs` with `bundled` and `extensions-full` into its `cdylib` (`https://raw.githubusercontent.com/paradedb/pg_analytics/v0.3.7/Cargo.toml`).

Source: https://raw.githubusercontent.com/duckdb/pg_duckdb/v1.2.2/Makefile
> DUCKDB_CMAKE_VARS = -DCXX_EXTRA=-fvisibility=default -DBUILD_SHELL=0 -DBUILD_PYTHON=0 -DBUILD_UNITTESTS=0 -DOVERRIDE_GIT_DESCRIBE=$(DUCKDB_VERSION)

- **The stated why (`Stated`):** `pg_duckdb`'s `docs/compilation.md` and `https://github.com/duckdb/pg_duckdb/pull/618` (`tristan957`, `CONTRIBUTOR`) state static linking was added to prevent `libduckdb.so` installation races and version conflicts across multiple DuckDB-embedding Postgres extensions:

Source: https://raw.githubusercontent.com/duckdb/pg_duckdb/v1.2.2/docs/compilation.md
> pg_duckdb supports statically linking the DuckDB library into the extension. This is mostly useful to ensure that the right DuckDB version is used if you have installed different versions, and/or to avoid installation conflicts with other Postgres extensions that require different versions of DuckDB.

Source: https://github.com/duckdb/pg_duckdb/pull/618
> pg_duckdb is not the only Postgres extension using DuckDB these days. If two extensions both dynamically link to libduckdb.so and install that library into the Postgres libdir, then it is a race to see which extension installs their libduckdb last. This can lead to undefined symbols in any of the DuckDB Postgres extensions.

  In `https://github.com/duckdb/pg_duckdb/issues/554#issuecomment-2612590425`, `JelteF` (`COLLABORATOR`) noted `pg_duckdb` built a slightly customized DuckDB for HTTP caching. For `pg_analytics`, **no stated rationale found** in `https://raw.githubusercontent.com/paradedb/pg_analytics/v0.3.7/README.md` or `Cargo.toml`.
- **The constraints behind the choice (`Stated` and `Inferred`):** Loaded via `dlopen` into a PostgreSQL backend process. **Inferred:** because `Makefile` passes `-DCXX_EXTRA=-fvisibility=default`, even `ReleaseStatic` builds DuckDB with default visibility, leaving open ELF interposition if another DuckDB extension is loaded in the same backend (**Follow-up 15**).
- **Costs and dissent (`Stated`):** In `https://github.com/duckdb/pg_duckdb/issues/554#issuecomment-2675254260`, user `theory` (`NONE`) hit `undefined symbol` errors co-installing `pg_duckdb` and `duckdb_fdw`, and remarked on the code-duplication cost of static linking across multiple extensions. Loading `postgres_scanner` inside `pg_duckdb` also triggered ELF symbol interposition with Postgres backend symbols (`https://github.com/duckdb/pg_duckdb/issues/1044`, fixed in C14).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision; `pg_analytics` has no stated rationale; and transfer rests on `Inferred` steps). `pg_duckdb` is a direct DuckDB `v2.0.1` embedding inside a host process where another extension may carry another DuckDB version; `pg_duckdb#618`'s stated why concerns an installation race over one `libduckdb.so` in a common directory, which bears on Wish 2 only where copies share an install path (none is established for a Python wheel); run-time symbol binding is a separate mechanism, and `Makefile`'s `-DCXX_EXTRA=-fvisibility=default` highlights the visibility gap in static DuckDB builds (**Follow-up 15**). Key differences: PostgreSQL loads extensions into a C server backend without CPython `abi3` wheels, `musllinux` policies, or Cargo `links` unification for a Rust host (`pg_analytics` is archived and targeted Postgres only).

#### C12. `duckdb-go` and `duckdb-go-bindings` (`v2.20001.0` / `v0.20001.0`)

- **What it does (`Stated`, read 2026-12-04 / 2026-12-05 UTC):** Links prebuilt static DuckDB `v2.0.1` archives via cgo by default for five platforms (`darwin-{amd64,arm64}`, `linux-{amd64,arm64}`, `windows-amd64`), distributed as per-platform Go modules from `go.duckdb.org` (`https://raw.githubusercontent.com/duckdb/duckdb-go-bindings/v0.20001.0/README.md`). Build tags `-tags=duckdb_use_lib` and `-tags=duckdb_use_static_lib` switch to user-supplied dynamic or static libraries. `README.md` explicitly states that static DuckDB on Linux does **not** produce a fully static executable:

Source: https://raw.githubusercontent.com/duckdb/duckdb-go/v2.20001.0/README.md
> On Linux, this does not make the executable fully static: it still depends on system libraries, including glibc.
> Use compatible build and runtime images, preferably the same distribution release.
> Avoid forcing static glibc linking with `-static`: runtime library loading can fail with an incompatible glibc.

- **The stated why (`Stated`):** In `https://github.com/duckdb/duckdb-go-bindings/pull/116`, `mlafeldt` (`MEMBER`) moved native archives out of git to `go.duckdb.org` because v2's `libduckdb_static.a` exceeded GitHub's 100 MB file limit. In `https://github.com/duckdb/duckdb-go/issues/223#issuecomment-6929655044`, `mlafeldt` stated he is exploring flipping the default to externally supplied libraries with an opt-in `/static` module. **No stated rationale found** in the saved `duckdb-go` / `duckdb-go-bindings` files addressing two DuckDB copies in one process (checked `README.md` of both repos, `duckdb-go#223`, `duckdb-go-bindings#72`, `#116`).

Source: https://github.com/duckdb/duckdb-go-bindings/pull/116
> Moves the bindings to DuckDB v2.0.0 and the native modules out of git. v2's `libduckdb_static.a` is 126–130 MB on linux and windows, over GitHub's 100 MB file limit, and the pack is already 1.8 GiB.

- **The constraints behind the choice (`Stated`):** Go `cgo` builds expect `go build` without a C++ DuckDB compilation step.
- **Costs and dissent (`Stated`):** `go mod vendor` copies all five platform modules (~729 MiB) even with `-tags=duckdb_use_lib`, triggering GitHub push rejections (`https://github.com/duckdb/duckdb-go/issues/223#issuecomment-6384962616`); users in `https://github.com/duckdb/duckdb-go-bindings/issues/72` (`samjewell`, `NONE`) reported a high glibc floor (~2.35) and no musl/Alpine prebuilt Go module (note: while `samjewell` wrote upstream DuckDB published no musl release libs, DuckDB `v2.0.1` now publishes `duckdb-{shared,static}-libs-linux-{amd64,arm64}-musl.tar.gz`, though `duckdb-go` still ships no musl module).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision; no stated rationale was found addressing two copies in one process; and transfer rests on `Inferred` steps). Documents a stated `libduckdb_static.a` size for v2.0.0 (126–130 MB on Linux and Windows), glibc floor sensitivity, absence of musl prebuilt modules, and `duckdb-go`'s statement that its static DuckDB linking on Linux leaves the executable depending on glibc (Section 7 Meaning 3). Key differences: Go `cgo` has no Cargo `links` unification, no Python `abi3` wheel matrix, and does not ship for `musllinux`.

#### C13. R's `duckdb` package (`duckdb/duckdb-r` `v2.0.1`)

- **What it does (`Stated`, read 2026-12-05 UTC):** Vendors ~1,700 DuckDB `.cpp` files (`src/duckdb.tar`) and compiles them into the R package shared object (`$(SHLIB)`), with an opt-in `DUCKDB_R_USE_SYSTEM_LIB=1` dev mode requiring an exact 10-character `DUCKDB_SOURCE_ID` commit match (`https://raw.githubusercontent.com/duckdb/duckdb-r/v2.0.1/DESCRIPTION`, `src/Makevars.in`, `configure`). Unless a location is set explicitly, stores extensions and secrets under an existing `~/.duckdb`; interactive sessions are offered its creation once; otherwise they go under `tempdir()` (`R/storage.R`).

Source: https://raw.githubusercontent.com/duckdb/duckdb-r/v2.0.1/configure
> # Opt-in mode: skip compilation of the ~1700 vendored .cpp files and
> # link the R package against a system-installed libduckdb instead.
> # Shrinks `R CMD INSTALL .` from minutes to seconds. Intended for local
> # development, CI smoke tests, and coding-agent iteration. Not for
> # `R CMD build` / CRAN-style tarballs: the resulting installation
> # depends on libduckdb being present at runtime.

Source: https://raw.githubusercontent.com/duckdb/duckdb-r/v2.0.1/R/storage.R
> #' By default the package never creates anything in your home directory on its own:
> #' downloaded extensions and stored secrets go under the R session's temporary directory
> #' unless a `~/.duckdb` directory already exists (or you point the package somewhere explicitly).

- **The stated why (`Stated`):** `configure` states vendoring avoids a runtime `libduckdb` dependency for CRAN tarballs, while `DUCKDB_R_USE_SYSTEM_LIB=1` cuts dev rebuilds from minutes to seconds and requires exact commit matching because R glue includes ~71 internal C++ headers. Collaborator `krlmlr` (`COLLABORATOR`, `https://github.com/duckdb/duckdb-r/issues/2389#issuecomment-4936828079`) stated why `v1.5.4.3` used a temporary directory unless configured (`v2.0.1` differs, see above; on 2026-07-21 `krlmlr` wrote of being about to propose a PR using `~/.duckdb` if it exists, `#issuecomment-5038755993`):

Source: https://github.com/duckdb/duckdb-r/issues/2389#issuecomment-4936828079
> Should be good in v1.5.4.3 now, on CRAN. This version won't store extensions in the library directory and will use the temporary directory unless configured (for CRAN conformance). See https://r.duckdb.org/reference/duckdb_storage_config.html for the one-time configuration.

  **No stated rationale found** in the saved files (`DESCRIPTION`, `Makevars.in`, `configure`, `R/storage.R`, `src/duckdb-win.def`, `#2389`, `#2541`) regarding CRAN size limits or R+Python (`reticulate`) dual-DuckDB coexistence.
- **The constraints behind the choice (`Stated`):** CRAN requires self-contained source packages and forbids unconfigured writes into user/library directories.
- **Costs and dissent (`Stated`):** Multi-minute compile times; duplicate extension downloads across R, CLI, and Python reported against `v1.5.4`, which stored them in the package library directory (`https://github.com/duckdb/duckdb-r/issues/2389`); and, in `https://github.com/duckdb/duckdb-r/issues/2541` (`krlmlr`, `COLLABORATOR`), the Windows arm64 link of `duckdb.dev 1.5.99.9003.1087` (`main` series, not the `v2.0.1` pin) failed on **68,813** exported symbols against the 65,535 PE limit; it was closed as fixed (`#issuecomment-5219071064`). At `v2.0.1`, `src/duckdb-win.def` lists only `R_init_duckdb` (**Inferred:** this addresses that failure):

Source: https://github.com/duckdb/duckdb-r/issues/2541
> ld.lld: error: too many exported symbols (got 68813, max 65535)

Source: https://raw.githubusercontent.com/duckdb/duckdb-r/v2.0.1/src/duckdb-win.def
> ; Windows export list. R's share/make/winshlib.mk links against
> ; <dll base>-win.def when it exists, and otherwise generates one from `nm` over
> ; every object -- which for this package means the whole vendored engine, past
> ; the 65535 ordinals a PE export table can address.

- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision; no stated rationale was found on dual-DuckDB coexistence; and transfer rests on `Inferred` steps). Documents multi-minute compilation of ~1,700 vendored C++ files at `v2.0.1`; a PE export-limit failure on a `main`-series snapshot (68,813 symbols on Windows arm64, which is not among decision 0007's six targets); and a `v2.0.1` storage policy that uses an existing `~/.duckdb` and does not create it unprompted (`R/storage.R`, bearing on Section 2.1's external writes). Key differences: CRAN distributes source packages for R rather than `abi3` binary wheels across six targets (including `musllinux`), and R has no Rust library host subject to Cargo `links`.

#### C14. DuckDB's scanner extensions (`duckdb-postgres`, `duckdb-sqlite`, `duckdb-mysql`)

- **What each does (`Stated`, read 2026-12-05 UTC):** `duckdb-postgres` (`https://raw.githubusercontent.com/duckdb/duckdb-postgres/d991bb15ae96ca17a8df9d54fdb12d514f18fa97/CMakeLists.txt`) compiles `libpq` with `-DFRONTEND=1` and links with `-Wl,-Bsymbolic` on non-Windows, non-Apple (ELF) targets. `duckdb-sqlite` (`https://raw.githubusercontent.com/duckdb/duckdb-sqlite/c22d3938a5dc4c22c44310b699143aa6960be67c/CMakeLists.txt` and `https://raw.githubusercontent.com/duckdb/duckdb-sqlite/c22d3938a5dc4c22c44310b699143aa6960be67c/src/sqlite/CMakeLists.txt`, compiling vendored `sqlite3.c`) and `duckdb-mysql` (`https://raw.githubusercontent.com/duckdb/duckdb-mysql/4402bde1b1e08ce51a5297a80713e3bb76f6c8c4/CMakeLists.txt`, linking `libmariadb`) set no `-Wl,-Bsymbolic`, visibility flag, or symbol renaming in their own saved `CMakeLists.txt` lines; their top-level files call DuckDB's `build_loadable_extension`. **Inferred:** if built with the `v2.0.1` helper as a `CPP` extension with `EXTENSION_STATIC_BUILD=1`, they inherit `CXX_VISIBILITY_PRESET hidden` with `-Wl,-exported_symbol` (macOS), or with `--exclude-libs,ALL` or a version script (GNU/Clang); what the released binaries export is **Follow-up 16**.

Source: https://raw.githubusercontent.com/duckdb/duckdb-postgres/d991bb15ae96ca17a8df9d54fdb12d514f18fa97/CMakeLists.txt
> if(NOT WIN32 AND NOT APPLE)
>   target_link_options(${LOADABLE_EXTENSION_NAME} PRIVATE "-Wl,-Bsymbolic")
> endif()

- **The stated why (`Stated`):** `duckdb-postgres` `CMakeLists.txt` and `https://github.com/duckdb/duckdb-postgres/pull/402` (`YuweiXiao`, `CONTRIBUTOR`) state `-Wl,-Bsymbolic` fixes ELF symbol interposition when `postgres_scanner` runs inside a PostgreSQL backend via `pg_duckdb` (`https://github.com/duckdb/pg_duckdb/issues/1044`):

Source: https://raw.githubusercontent.com/duckdb/duckdb-postgres/d991bb15ae96ca17a8df9d54fdb12d514f18fa97/CMakeLists.txt
> # Fix for ELF symbol conflict when loaded inside PostgreSQL backend Use
> # -Bsymbolic to force the extension to prefer its own symbols over global ones
> # This fixes the pg_link_canary_is_frontend() check failure where calls from
> # within this extension resolve to the backend's version (returns false) instead
> # of ours (returns true)

  For `duckdb-sqlite` and `duckdb-mysql`, **no stated rationale found** in their saved `CMakeLists.txt` files for not setting `-Wl,-Bsymbolic`.
- **The constraints behind the choice (`Stated` and `Inferred`):** Loadable extensions run inside arbitrary host processes (including Postgres backends), where ELF global-scope symbols preempt identically named symbols inside loaded DSOs unless bound locally. Whether `duckdb-sqlite` interacts with Python's `sqlite3` is **Follow-up 16**.
- **Costs and dissent (`Stated`):** Before PR `#402`, attaching Postgres/DuckLake from inside `pg_duckdb` failed in production (`https://github.com/duckdb/pg_duckdb/issues/1044`: `libpq is incorrectly linked to backend functions`).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision; `duckdb-sqlite`/`duckdb-mysql` state no rationale for omitting `-Wl,-Bsymbolic`; and transfer rests on `Inferred` steps). `duckdb-postgres`'s stated why (`#402` / `pg_duckdb#1044`) gives a production instance of ELF global-before-local interposition breaking a DuckDB-adjacent DSO loaded into a host process that exports matching symbol names — the ELF lookup rule analyzed in Section 2.1. The colliding definitions were the backend's and the frontend's versions of one function, not two DuckDB definitions. Key differences: `-Wl,-Bsymbolic` is ELF-only (omitted on macOS), scanner extensions are loaded by DuckDB rather than shipped as `abi3` wheels across six targets or linked into a Rust host binary, and released `duckdb-sqlite`/`duckdb-mysql` exports remain unmeasured (**Follow-up 16**).

#### C15. PyO3 extensions depending on `duckdb` / `libduckdb-sys` (crates.io census & saved manifests)

- **What exists (`Stated`, read 2026-12-04 / 2026-12-05 UTC; registry endpoints unpinnable):** Across all saved crates.io reverse-dependency pages (`https://crates.io/api/v1/crates/duckdb/reverse_dependencies?per_page=100&page=1`..`6` and `.../libduckdb-sys/...`), `duckdb` has 305 reverse-dependent crates (220 specifying `bundled*`) and `libduckdb-sys` has 16 (2 specifying `bundled*`). Three crates on `duckdb` have Python-related names (`opendbpylot` `0.3.0` with `["bundled"]`, `rustac-py` `0.9.19` default features, `veloq-pytorch-query` `0.6.3` with `["bundled", "parquet"]`). Four saved PyO3 `cdylib` `Cargo.toml` manifests show mixed choices: `pathwaycom/pathway` (`fa3b71f8`, `abi3-py310`) and `cofin/vertebra` (`d79dfbe6`) enable `bundled`; `stac-utils/rustac-py` (`15c0a3aa`) exposes opt-in `duckdb-bundled`; and `chunkhound/chunkhound` (`0e821401`, `abi3-py310`) disables Cargo `bundled`, downloading shared `libduckdb` via `DUCKDB_DOWNLOAD_LIB=1` and a self-relative RPATH:

Source: https://raw.githubusercontent.com/pathwaycom/pathway/fa3b71f81f31d921c2fcc99569a9ad6917a358a4/Cargo.toml
> duckdb = { version = "1.10506.1", features = ["bundled", "json"] }

Source: https://raw.githubusercontent.com/chunkhound/chunkhound/0e821401687258dc4074c7a403dfd62c4facc377/Cargo.toml
> # duckdb build mode is controlled by env vars, not Cargo features (duckdb default = []).
> # DUCKDB_DOWNLOAD_LIB=1 downloads the precompiled shared lib from GitHub; it's
> # linked dynamically and resolved via a self-relative RPATH/DLL search set up
> # by RUSTFLAGS and scripts/copy_duckdb_runtime.py.

- **The stated why (`Stated`):** **No stated rationale found** in any of the four saved `Cargo.toml` manifests (`pathway`, `https://raw.githubusercontent.com/cofin/vertebra/d79dfbe659d24a5fa370b509846a3cb2a81696b4/src/rs/vertebra-duckdb/Cargo.toml`, `https://raw.githubusercontent.com/stac-utils/rustac-py/15c0a3aa74d0d18ed51d6b79a73b6c75f7322c7b/Cargo.toml`, `chunkhound`) or crates.io reverse-dependency JSONs regarding coexistence with a host Python process's `duckdb` package (issue trackers not audited, and shipped artifacts and runtime lookup not inspected — **Follow-up 17**).
- **The constraints behind the choice (`Stated`):** `chunkhound`'s manifest states that its direct `libduckdb-sys` dependency exists to receive `DEP_DUCKDB_INCLUDE`, which Cargo passes to immediate dependents only, and that a version differing from `duckdb`'s fails to resolve.
- **Costs and dissent (`Stated`):** `chunkhound` pins `=1.10504.0` to avoid a macOS CI compaction bug in `1.10505.0`; no dual-DuckDB conflict is recorded in the saved manifests.
- **Fit (`Informs`):** Informs, does not justify (**no stated rationale found** in any saved manifest on coexistence with a Python host's `duckdb` package, and DuckDB is a leaning). Shows that saved PyO3 `cdylib` manifests using `duckdb` diverge between Cargo `bundled`, opt-in `duckdb-bundled`, and dynamic `DUCKDB_DOWNLOAD_LIB=1` with self-relative RPATH, as configured, and that `chunkhound`'s manifest takes a direct `libduckdb-sys` dependency for `links` metadata and says a version mismatch with `duckdb` fails to resolve. Key differences: none of the saved manifests addresses dual-DuckDB host coexistence, `musllinux`, or a dual Python+Rust library audience (**Follow-up 17**).

---

### 6.4 Comparables that chose otherwise

The seven comparables below each include a path other than silent private isolation: sharing the host's or system's copy (in some, with a bundled fallback or opt-in), shipping a bundled copy with a documented conflict risk, or detecting or managing duplicate runtimes at run time.

#### O1. CPython's `sqlite3` module (`python/cpython` `v3.15.2`) — *shares the host's system SQLite*

- **What it does (`Stated`, read 2026-12-04 UTC):** CPython's standard-library `sqlite3` module does not embed SQLite in the CPython tree; Unix builds link an external `libsqlite3` (`LIBSQLITE3_CFLAGS`/`LIBSQLITE3_LIBS` in `Doc/using/configure.rst`), sharing the host OS's library. By contrast, python.org's macOS installer script (`https://raw.githubusercontent.com/python/cpython/v3.15.2/Mac/BuildScript/README.rst`) builds and bundles its own SQLite and OpenSSL.

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Doc/library/sqlite3.rst
> The :mod:`!sqlite3` module was written by Gerhard Häring.  It provides an SQL interface
> compliant with the DB-API 2.0 specification described by :pep:`249`, and
> requires the third-party `SQLite <https://sqlite.org/>`_ library.

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Doc/using/configure.rst
> .. option:: LIBSQLITE3_CFLAGS
> .. option:: LIBSQLITE3_LIBS
>
>    C compiler and linker flags for ``libsqlite3``, used by :mod:`sqlite3`

- **The stated why:** **No stated rationale found** in `Doc/library/sqlite3.rst`, `Doc/using/configure.rst`, or `Mac/BuildScript/README.rst` at `v3.15.2`. **Inferred:** as a language runtime packaged by OS distributions, CPython defers shared C libraries to the host OS where system packages exist, while bundling them in standalone installers where OS copies lag.
- **The constraints behind the choice (`Stated` and `Inferred`):** Shipped inside every CPython build across OS distros and standalone installers.
- **Costs and dissent (`Stated`, via C2):** APSW (`https://raw.githubusercontent.com/rogerbinns/apsw/3.54.1.0/doc/install.rst`) notes OS-packaged SQLite may trail SQLite and APSW releases by a year or more; meanwhile, another extension privately bundling SQLite (C2) still faces SQLite's POSIX lock hazard if both open the same database file (C10).
- **Fit (`Informs`):** Informs, does not justify (**no stated rationale found** in the saved CPython `v3.15.2` docs, and DuckDB is a leaning). Shows the system-shared alternative where an ABI-stable OS library exists across platforms, contrasted with python.org's macOS installer, which bundles SQLite (that lagging OS copies are the reason is `Inferred`). Key differences: `libduckdb` is not a standard OS library across decision 0007's six targets, DuckDB broke default storage forward compatibility at v2.0 (an on-disk consequence of which engine version is selected, separate from native ABI compatibility), and CPython is a host interpreter rather than an in-process Rust+Python client library.

#### O2. `psycopg2-binary` (`2.9.13`) and `psycopg` 3 (`3.3.9`) — *accepts bundled-library conflict in binary wheels; advises host-linked builds for production*

- **What it does (`Stated`, read 2026-12-04 UTC):** Since 2.7.4 (2018), `psycopg2` split into source-only `psycopg2` (linked to host `libpq`/`libssl`) and wheel-only `psycopg2-binary` (bundling `libpq`/`libssl`), warning that `psycopg2-binary`'s `libssl` may segfault with Python's `ssl` module under concurrency and advising against using `psycopg2-binary` in production or as a library dependency (`doc/src/install.rst`). Psycopg 3 (`https://raw.githubusercontent.com/psycopg/psycopg/3.3.9/docs/basic/install.rst`) offers bare `psycopg` (pure Python over system `libpq` via `ctypes`), `psycopg[c]` (compiled against system `libpq`/`libssl`, preferred for production), and `psycopg[binary]` (bundled wheels, labelled `(recommended for most users)`, with the `libssl` segfault warning removed).

Source: https://raw.githubusercontent.com/psycopg/psycopg2/2.9.13/doc/src/install.rst
>     The `!psycopg2` wheel package comes packaged, among the others, with its
>     own ``libssl`` binary. This may create conflicts with other extension
>     modules binding with ``libssl`` as well, for instance with the Python
>     `ssl` module: in some cases, under concurrency, the interaction between
>     the two libraries may result in a segfault. In case of doubts you are
>     advised to use a package built from source.

- **The stated why (`Stated`):** Lead maintainer Daniele Varrazzo (`dvarrazzo`, `MEMBER`, `https://www.psycopg.org/articles/2018/02/08/psycopg-274-released/`, unpinnable, read 2026-12-04 UTC; and `psycopg2#674`) traced the segfaults to `libpq` calling a non-reentrant OpenSSL initializer while two `libssl` copies were loaded, and stated the conflict was unsolvable inside wheels:

Source: https://github.com/psycopg/psycopg2/issues/674#issuecomment-371100012
> The libssl one is not a solvable problem. If it is a problem for you forget the wheels.

- **The constraints behind the choice (`Stated`):** `libpq` pulls in `libssl`/`libcrypto` (also loaded by Python's `ssl` module), and bundling TLS libraries in wheels decouples them from OS security updates (`https://raw.githubusercontent.com/psycopg/psycopg/3.3.9/docs/basic/install.rst`).
- **Costs and dissent (`Stated`):** Splitting packages created dependency-graph friction when libraries depended on `psycopg2-binary` (`https://github.com/psycopg/psycopg2/issues/674#issuecomment-371254647`, Varrazzo: `"uncharted waters"`); Psycopg 3 requires libraries to depend on bare `psycopg` and defer backend selection to the application.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). Varrazzo's stated why (`psycopg2#674`) documents both the failure mode of dynamically bundling a library that conflicts with the Python host (`libssl` vs Python's `ssl`) and the ecosystem friction of shipping a bundled wheel as a library dependency (which led Psycopg 3 to split library dependency from application backend choice). Key differences: `libssl` is also used by CPython's own `ssl` module, whereas a DuckDB copy arrives through something the host adds (the `duckdb` package, `adbc_driver_duckdb` loading `_duckdb`, or another native library); Psycopg bundles `libpq`/`libssl` dynamically rather than via a Rust `cdylib` export allowlist; and Psycopg has no Rust library crate host.

#### O3. `threadpoolctl` (`3.8.0`), `scikit-learn` (`1.9.1`), and LLVM/Intel OpenMP (`llvmorg-23.1.7`) — *refuses duplicate runtimes at runtime or mitigates them dynamically*

- **What it does (`Stated`, read 2026-12-04 UTC):** LLVM/Intel OpenMP (`https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-23.1.7/openmp/runtime/src/kmp_runtime.cpp`, `en_US.txt`) registers each loaded runtime copy via a per-process marker and aborts with a fatal `DuplicateLibrary` error if a second copy initializes unless `KMP_DUPLICATE_LIB_OK=TRUE` is set. Conversely, `threadpoolctl` (`https://raw.githubusercontent.com/joblib/threadpoolctl/3.8.0/README.md`) introspects multiple loaded OpenMP/BLAS runtimes at runtime to bound their thread pools, and `scikit-learn` (`https://raw.githubusercontent.com/scikit-learn/scikit-learn/1.9.1/doc/computing/parallelism.rst`) uses it internally.

Source: https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-23.1.7/openmp/runtime/src/kmp_runtime.cpp
>       case 1: { // Neighbor is alive.
>         // Check it is allowed.
>         char *duplicate_ok = __kmp_env_get("KMP_DUPLICATE_LIB_OK");
>         if (!__kmp_str_match_true(duplicate_ok)) {
>           // That's not allowed. Issue fatal error.
>           __kmp_fatal(KMP_MSG(DuplicateLibrary, KMP_LIBRARY_FILE, file_name),
>                       KMP_HNT(DuplicateLibrary), __kmp_msg_null);
>         }

- **The stated why (`Stated`):** LLVM OpenMP's catalog (`en_US.txt`) states multiple OpenMP runtimes degrade performance, crash, or silently produce wrong results, and advises avoiding static linking of the OpenMP runtime in any library. `threadpoolctl`'s `https://raw.githubusercontent.com/joblib/threadpoolctl/3.8.0/multiple_openmp.md` states multiple OpenMP runtimes are formally undefined behavior yet unavoidable in Python's multi-compiler wheel ecosystem, with `libomp` (LLVM) + `libiomp` (Intel) causing unrecoverable crashes/deadlocks attributed to colliding symbol names:

Source: https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-23.1.7/openmp/runtime/src/i18n/en_US.txt
> DuplicateLibrary             "This means that multiple copies of the OpenMP runtime have been "
>                              "linked into the program. That is dangerous, since it can degrade "
>                              "performance or cause incorrect results. "

- **The constraints behind the choice (`Stated`):** OpenMP and OpenBLAS manage process-wide CPU thread pools across independently packaged wheels built with GCC, Clang, and ICC.
- **Costs and dissent (`Stated`):** Even calling `threadpoolctl` can crash under `libomp` + `libiomp` (`multiple_openmp.md`), and uncoordinated thread pools cause CPU oversubscription (`scikit-learn` `parallelism.rst`).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). Directly parallels the non-symbol, process-level resource side of two copies in one process: uncoordinated thread pools that can oversubscribe CPU cores (compare DuckDB's per-instance `threads`, `async_threads`, and 80% `memory_limit` defaults, **Follow-up 8**), plus `threadpoolctl`'s record of `libomp`/`libiomp` symbol-name crashes across wheels. Key differences: no DuckDB counterpart to LLVM OpenMP's duplicate-runtime guard was looked for or established here, DuckDB's per-instance pools are configurable at runtime, and these comparables have no Rust `rlib` host audience or `abi3` six-target wheel policy for a database engine.

#### O4. `mpi4py` (`4.1.2`) — *shares the host's MPI via ABI-agnostic wheels*

- **What it does (`Stated`, read 2026-12-04 UTC):** Never bundles MPI inside `mpi4py` wheels. Since `4.1.0`/`4.1.1` (`https://raw.githubusercontent.com/mpi4py/mpi4py/4.1.2/CHANGES.rst`), it ships `cp310-abi3` ABI-agnostic wheels (`MPI4PY_BUILD_MPIABI`) that dynamically link at runtime against the host's MPI or separate companion MPI wheels (`mpich`, `openmpi`, `impi-rt`).

Source: https://raw.githubusercontent.com/mpi4py/mpi4py/4.1.2/INSTALL.rst
> Externally-provided MPI implementations may come from a system package
> manager, sysadmin-maintained builds accessible via module files, or
> customized user builds. Such usage is supported and encouraged.

- **The stated why (`Stated`):** Maintainers Lisandro Dalcin (`dalcinl`, `MEMBER`, `#issuecomment-791609927`, `#issuecomment-1128815536`) and Leo Fang (`leofang`, `MEMBER`, `#issuecomment-791570335`, `#issuecomment-791573984`) stated three reasons in `mpi4py#28`: (1) in-process C/C++ components must share the exact same MPI library; (2) HPC clusters use custom fabric-tailored MPI builds; (3) MPI depends on external launch infrastructure (`mpiexec`):

Source: https://github.com/mpi4py/mpi4py/issues/28#issuecomment-791573984
> Another issue with MPI built in wheels is interoperability. Not all Python MPI programs perform MPI operations only on top of mpi4py. There could be some components of the program accessing MPI APIs directly at C/C++ level. In order for all these components to correctly use the same MPI library, they must be built against the same MPI at build time, and get the linking right at runtime.

- **The constraints behind the choice (`Stated`):** MPI is a process-wide and cross-process coordination runtime tied to external launchers and hardware fabrics.
- **Costs and dissent (`Stated`):** Users may need `LD_LIBRARY_PATH`, `module load`, or manual symlinks on Ubuntu <=22.04 (`libmpich.so.12` vs `libmpi.so.12`); the mpi4py project's MPICH and Open MPI wheels carry a warning that they "may lack support for features like GPU awareness (CUDA/ROCm) and C++/Fortran bindings" and that external MPI installations are recommended in production, while the same file calls Intel's MPI wheels "production-grade" (`INSTALL.rst`). No `musllinux` wheels are published.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). Maintainers' stated reasons (`#28`: in-process C/C++ components must share one MPI library, plus cluster fabric/launcher coupling) clarify when sharing the host's native library is forced by cross-component interoperability. Key differences: the specification's text names no native engine object exchanged with the host; `mpi4py` ships `cp310-abi3` wheels with zero `musllinux` support and has no Rust library crate host.

#### O5. `libz-sys` and `libz-ng-sys` (`1.1.34`; manifests `1.1.33`) — *links system `libz` dynamically by default; prefixed separate crate for coexistence*

- **What it does (`Stated`, read 2026-12-04 / 2026-12-05 UTC):** `libz-sys` (`https://raw.githubusercontent.com/rust-lang/libz-sys/1.1.34/Cargo.toml`, `links = "z"`) dynamically links system `libz` via `pkg-config` by default on Unix, falling back to static bundled stock `zlib` (compiled with `-fvisibility=hidden` in `https://raw.githubusercontent.com/rust-lang/libz-sys/1.1.34/build.rs`) on Windows, when `static`/`LIBZ_SYS_STATIC=1` is set, or when absent (`LIBZ_SYS_STATIC=0` overrides transitive `static`). For coexistence with stock `zlib`, the same repo publishes `libz-ng-sys` (`https://raw.githubusercontent.com/rust-lang/libz-sys/1.1.34/Cargo-zng.toml`, `links = "z-ng"`) using `zng_`-prefixed symbols.

Source: https://raw.githubusercontent.com/rust-lang/libz-sys/1.1.34/README.md
> By default, `libz-sys` uses stock zlib, primarily because doing so allows the
> use of a shared system zlib library if available.

Source: https://raw.githubusercontent.com/rust-lang/libz-sys/1.1.34/README-zng.md
> The native API is almost identical to the zlib-compat API, except
> that some types use more correct sizes (rather than the sizes required for zlib
> compatibility), and the functions all have a `zng_` prefix. The latter allows
> zlib and zlib-ng to coexist in the same program.

- **The stated why (`Stated`):** `README.md` states stock `zlib` is default to allow sharing the system library, warns that `zlib-ng` compat mode conflicts if stock `zlib` is dynamically pulled in, and `README-zng.md` states the `zng_` prefix lets `zlib` and `zlib-ng` coexist in one program. No stated rationale was found in `README.md`, `Cargo.toml`, or `build.rs` for `-fvisibility=hidden`.
- **The constraints behind the choice (`Stated`):** `libz` has a long-stable ABI present on almost every Unix host; `libz-ng-sys` is possible only because upstream `zlib-ng` supports a prefixed C ABI and a distinct `links` name.
- **Costs and dissent (`Stated`):** Maintainer `Byron` (`MEMBER`, `https://github.com/rust-lang/libz-sys/pull/275`) noted complexity and debate over `build.rs` override semantics under Cargo's additive feature model.
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision; no stated rationale was found for `-fvisibility=hidden`; and transfer rests on `Inferred` steps). Illustrates the two Rust-ecosystem patterns under Cargo's `links` rule: sharing one system library by default (`libz-sys`, `links = "z"`) versus coexisting in one Cargo graph via a separate `-sys` crate with its own `links` value (`libz-ng-sys`, `links = "z-ng"`) backed by an upstream symbol prefix (`zng_`). Key differences: DuckDB `v2.0.1` has neither a ubiquitous system library across the six targets nor an upstream prefixed C/C++ ABI analogous to `zng_`; and `libz-sys` has no Python `abi3` wheel audience.

#### O6. `openssl-sys` and `openssl-src` (`openssl-v0.10.82` / `0.9.118`; `400.0.3+4.0.4`) — *links system OpenSSL dynamically by default; refuses silent vendoring*

- **What it does (`Stated`, read 2026-12-04 UTC):** `openssl-sys` (`https://raw.githubusercontent.com/rust-openssl/rust-openssl/openssl-v0.10.82/openssl-sys/Cargo.toml`, `links = "openssl"`) discovers system OpenSSL/LibreSSL by default and prefers dynamic over static linking whenever both exist (`build/main.rs`). Opt-in `vendored` compiles static OpenSSL via `openssl-src` (`https://raw.githubusercontent.com/alexcrichton/openssl-src-rs/400.0.3%2B4.0.4/src/lib.rs`, `no-shared`, `no-module`, no `-fvisibility=hidden`, no symbol renaming; overridden by `OPENSSL_NO_VENDOR`).

Source: https://raw.githubusercontent.com/rust-openssl/rust-openssl/openssl-v0.10.82/openssl-sys/build/main.rs
>     // Ok, we've got not explicit preference and can *either* link statically or
>     // link dynamically. In the interest of "security upgrades" and/or "best
>     // practices with security libs", let's link dynamically.

- **The stated why (`Stated`):** `build/main.rs` prefers dynamic linking for security upgrades. Maintainer `sfackler` (`COLLABORATOR`, `rust-openssl#1835`) rejected automatic vendored fallback so users explicitly choose their TLS library rather than silently getting static OpenSSL instead of LibreSSL:

Source: https://github.com/rust-openssl/rust-openssl/pull/1835#issuecomment-1460079359
> People should be explicitly making a choice about where their OpenSSL is coming from. I don't really want things to "work" but secretly via a vendored OpenSSL because they had a typo in their environment setup or whatever.

- **The constraints behind the choice (`Stated`):** Large, security-sensitive library with multiple ABI-divergent major versions and forks; vendoring requires Perl, `make`, and a C compiler. (Note `deny.toml` in this repository bans `openssl-sys`.)
- **Costs and dissent (`Stated`, read 2026-12-05 UTC):** Vendored OpenSSL crashed alongside BoringSSL on iOS (`https://github.com/rust-openssl/rust-openssl/issues/2198#issuecomment-1978663404`, `sfackler`: `"You'd minimally need to stop using the vendored feature"`) and pinned users onto OpenSSL 3.6.3 missing 3.6.4/3.6.5 security fixes (`https://github.com/rust-openssl/rust-openssl/issues/2714`).
- **Fit (`Informs`):** Informs, does not justify (DuckDB is a leaning, not a decision, and transfer rests on `Inferred` steps). `sfackler`'s stated why (`#1835`: refusing silent vendoring so hosts explicitly choose where a native library comes from), the iOS BoringSSL crash (`#2198`), and security-fix lag in pinned vendored copies (`#2714`) directly inform the Rust-host trade-off between silent bundling and host control. Key differences: `openssl-sys` is banned by this repository's `deny.toml`, OpenSSL is a security-critical C library installed on most OS hosts, and `openssl-sys` does not ship Python `abi3` wheels across six targets.

#### O7. `pg_mooncake` (`Mooncake-Labs/pg_mooncake` `v0.3`) — *shares `pg_duckdb`'s DuckDB instance*

- **What it does (`Stated`, read 2026-12-05 UTC):** The Rust/`pgrx` PostgreSQL extension `pg_mooncake` depends on a pinned `pg_duckdb` submodule (`v1.0.0-mooncake.1`, DuckDB `v1.4.1`) and requires `pg_duckdb` to be preloaded first in `shared_preload_libraries` (`https://raw.githubusercontent.com/Mooncake-Labs/pg_mooncake/v0.3/Makefile`).

Source: https://raw.githubusercontent.com/Mooncake-Labs/pg_mooncake/v0.3/README.md (line breaks collapsed)
> It depends on [pg_duckdb][pgduckdb-link], which is included as a submodule and built from source along with DuckDB. The submodule is the `v1.0.0-mooncake` branch of [Mooncake-Labs/pg_duckdb][pgduckdb-fork-link] (tag `v1.0.0-mooncake.1`): pg_duckdb 1.0.0 on DuckDB v1.4.1 plus the upstream fix for its TimeZone hook (duckdb/pg_duckdb#981), without which a configuration reload crashes every session that has run a DuckDB query. Use this pg_duckdb rather than a separately installed one.

- **The stated why (`Stated`):** In `https://github.com/duckdb/pg_duckdb/pull/893`, contributor `dpxcc` (`CONTRIBUTOR`) describes subextension hooks for registering table access methods and attaching DuckDB storage extensions, and states this reuse benefit:

Source: https://github.com/duckdb/pg_duckdb/pull/893
> Even better, the DuckDB extension can detect at runtime whether it is running inside Postgres with pg_duckdb or in standalone DuckDB, and adjust its logic accordingly. This allows the same extension to be used seamlessly in both environments

  The same contributor's comment (`https://github.com/duckdb/pg_duckdb/pull/893#issuecomment-3204792310`) points to an example:

Source: https://github.com/duckdb/pg_duckdb/pull/893#issuecomment-3204792310
> Here is a full working example of basing pg_mooncake on top of pg_duckdb:

  **No stated rationale found** for `pg_mooncake` sharing `pg_duckdb`'s DuckDB rather than embedding another (checked: the `v0.3` `README.md` and `Makefile`, the PR `#893` body and issue comment, and its two review comments). **Inferred:** subextensions using these hooks run on `pg_duckdb`'s DuckDB and need not embed their own for that purpose.
- **The constraints behind the choice (`Stated`):** Runs inside a PostgreSQL server that already hosts `pg_duckdb`.
- **Costs and dissent (`Stated`):** Version coupling: the `Makefile` says the DuckDB version `duckdb_mooncake` is built for must equal `pg_duckdb`'s, which CI checks. Separately, for a fix, `pg_mooncake` `v0.3` builds a forked `pg_duckdb` submodule (`v1.0.0-mooncake.1`: 1.0.0 on DuckDB `v1.4.1` plus the upstream TimeZone-hook fix) and says to use it rather than a separately installed one (`README.md`).
- **Fit (`Informs`):** Informs, does not justify (**no stated rationale found** for sharing `pg_duckdb`'s DuckDB rather than embedding another, and DuckDB is a leaning). Shows a version constraint alongside sharing a host component's DuckDB (`duckdb_mooncake`'s DuckDB version must equal `pg_duckdb`'s, `Makefile`); `README.md` ties the particular forked `pg_duckdb` to the TimeZone-hook fix. Key differences: `pg_mooncake` is a PostgreSQL subextension hooking into `pg_duckdb`'s query/storage engine, whereas Transect is an in-process Rust+Python library whose host may not load DuckDB at all, has no specified sharing of DuckDB objects with the host, and ships `abi3` wheels across six targets.

---

## 7. Meanings of "single statically linked binary"

Because decision 0003 ships two different kinds of artifacts — a Python wheel (`transectpy`, built from a Rust `cdylib` shared library loaded by CPython) and Rust library crates (`transect`, `libtransect`, linked into a Rust host binary) — the phrase "a single statically linked binary" in the maintainer's note maps to at least four distinct technical artifacts (labelled item by item below, drawing on Groups A, C, D, and F), each serving the note's two wishes (Wish 1: packaging as a single statically linked binary; Wish 2: version independence from a Python or Rust host) differently:

1. **A Python extension module (`.so` on Linux, `.dylib`/`.so` on macOS) with DuckDB statically linked inside it (`crate-type = ["cdylib"]` + `libduckdb.a`).**
   - **Stated:** A Python native extension cannot be an OS-static executable: CPython loads it via `dlopen` (`Python/dynload_shlib.c`). PEP 656 also puts statically linked interpreters outside the `musllinux` tags:

Source: https://raw.githubusercontent.com/python/peps/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0656.rst (line breaks collapsed)
> Statically linked interpreters or mixed builds with other libc implementations (such as glibc) are out of scope and not supported by platform tags defined in this document.

     It is "a single binary" in the sense of **one extension module containing DuckDB**, with no separate `libduckdb` in that build (other runtime libraries may still be grafted), as the build sources of `_duckdb`, `cryptography`, `grpcio`, and `apsw` configure static linking of their C/C++ libraries into one extension module.
   - **Inferred (Follow-ups 1, 7):** Static linking of DuckDB into the module would not by itself remove dynamic dependencies on platform and C++ runtime libraries. Under `libduckdb-sys` `bundled` with `cc-rs` defaults (neither `CXXSTDLIB` nor `CXXSTDLIB_STATIC` set), the build would be expected to link the platform C library and `libstdc++` (on macOS, or with a Clang that uses `libc++`, `libc++`). `auditwheel-6.8.2`'s `musllinux` policy leaves `libstdc++.so.6` and `libgcc_s.so.1` off `lib_whitelist`, so a `musllinux` wheel needing them dynamically would be expected to carry grafted copies. The exact `DT_NEEDED` entries, Mach-O load commands, and repaired-wheel contents are not established here.
   - **Wishes served (`Inferred`):** *Wish 1:* partially serves it for the Python distribution — one extension module containing DuckDB, with no separate `libduckdb` file, though still a `dlopen`-loaded shared object expected to link platform/C++ runtimes dynamically (and potentially grafted `libstdc++`/`libgcc_s` on `musllinux`, **Follow-up 7**) and inapplicable to the Rust crate audience. *Wish 2:* applies to the Python host audience only; linking `libduckdb.a` into a `rustc` `cdylib` places its symbols under `rustc`'s `--version-script` (`local: *;`) / `-exported_symbols_list` rather than shipping a separate unhidden `libduckdb` shared library, and avoids Cargo unification with `_duckdb`, while leaving glibc `STB_GNU_UNIQUE`, GNU-toolchain C++ RTTI/exception matching, `RTLD_GLOBAL` promotion, macOS `N_WEAK_DEF`, process-wide resources, POSIX file locks, and `~/.duckdb/` writes to **Follow-ups 1–5, 7–10, 18**.
2. **A Python wheel carrying a separate bundled shared `libduckdb` (`download-lib` + `auditwheel`/`delocate` repair).**
   - **Inferred (Follow-up 1):** Not a single binary: in this variant, `auditwheel`/`maturin` repair would be expected to graft a hash-suffixed `libduckdb-<hash>.so` (and on `musllinux`, `libstdc++`/`libgcc_s` if needed dynamically), and `delocate` to copy `libduckdb.dylib` into `.dylibs/` with a `/DLC/` `install_name_id`. The `rustc` `cdylib` export script (`--version-script` / `-exported_symbols_list`) applies only to `_transectpy.so`, not to the separate `libduckdb` shared library.
   - **Wishes served (`Inferred`):** *Wish 1:* does not serve it — the wheel carries a separate dynamic `libduckdb` beside `_transectpy` (and `download-lib` at `v1.20001.0` does not cover `musllinux`, where support landed post-pin in PR #968 requiring `-crt-static`). *Wish 2:* targets the Python host audience only; it could let the wheel select and locate its own DuckDB version, while symbol binding and co-loading stay open, since it leaves `libduckdb`'s exported C and C++ symbols outside `rustc`'s `cdylib` export allowlist, exposing the grafted library to ELF global-before-local interposition (compare C3 `cryptography#3804`), glibc `STB_GNU_UNIQUE` and GNU-toolchain RTTI rules (musl: **Follow-up 3**), and macOS `N_WEAK_DEF` coalescing (**Follow-ups 1–5, 8–10, 18**). Does not apply to a Rust host binary.
3. **A Rust library crate (`rlib`) statically linking `libduckdb.a` into a Rust host executable (`bin`).**
   - **Stated:** `transect` and `libtransect` are library crates, not executables. **Inferred (Follow-up 6):** Static linking of `libduckdb.a` occurs when the Rust host links its final `bin`: on glibc Linux and macOS, that executable would be expected still to link dynamically against `libc`/`libSystem` and `libstdc++`/`libc++` (for Go binaries on Linux, `duckdb-go`'s `README.md` states: `"On Linux, this does not make the executable fully static: it still depends on system libraries, including glibc"`). Within one Cargo graph, Cargo's SemVer unification and, between packages that both declare it, `links = "duckdb"` apply before the linker runs (Section 2.2).
   - **Wishes served (`Inferred`):** *Wish 1:* partially serves it for a Rust host binary, including one whose own DuckDB dependency unifies into the same statically linked copy (at the cost of separate version selection) — `libduckdb.a` links into the host's single executable rather than shipping a separate `libduckdb` shared library, though glibc Linux and macOS executables still dynamically depend on system C and C++ libraries (**Follow-up 6(b)**); inapplicable to Python wheels. *Wish 2:* for a Rust host with its own DuckDB, if Cargo unifies the versions, independent selection is lost; if it rejects the graph, there is no binary; if two native copies reach the link, their binding is open (**Follow-ups 6(c)–(d)**). In detail, for a Rust host whose own dependencies include DuckDB, Cargo unifies SemVer-compatible `libduckdb-sys` versions (or fails on incompatible bounds), rejects two SemVer-incompatible packages both declaring `links = "duckdb"` (older packages without it, and separately loaded copies, fall outside that rule), and unifies additive features of one `libduckdb-sys` package within the applicable build context (Section 2.2), which can leave `bundled` and `download-lib` both enabled, with `build.rs` then choosing the branch; even bypassing `links = "duckdb"` places two unprefixed copies into one static link unit where ELF hidden visibility does not affect intra-link resolution (Section 2.2, **Follow-ups 6(c)–(d), 11**).
4. **A fully OS-static Rust executable (`+crt-static` on musl Linux).**
   - **Stated:** `x86_64-unknown-linux-musl` links the C runtime statically by default (`rust-lang/reference` `8ae7bb4e`, `src/linkage.md`); musl's static `dlopen` is a stub returning `"Dynamic loading not supported"` (`musl-v1.2.6`, `src/ldso/dlopen.c`).
   - **Inferred (Follow-up 6):** This meaning applies to a standalone musl Rust executable, not to a Python wheel, and such an executable could not load a DuckDB loadable extension through `dlopen`. The `aarch64-unknown-linux-musl` default, and whether a `+crt-static` `bin` linking `libduckdb.a` and `stdc++` builds as an OS-static executable (no `DT_NEEDED`, no `PT_INTERP`), are not established here.
   - **Wishes served (`Inferred`):** *Wish 1:* would match "a single statically linked binary" literally if the build yields a fully static executable (`stdc++` also static, no `DT_NEEDED` or `PT_INTERP`), which is not established (**Follow-up 6(b)**), for the configuration studied here, a standalone musl Linux Rust executable; it does not apply to `transectpy` wheels, and glibc and macOS static configurations were not examined. *Wish 2:* subject to the same Cargo graph and single-link-unit constraints as Meaning 3 for a Rust host (**Follow-up 6**), inapplicable to a Python host, and prevents `dlopen`-based DuckDB loadable extensions from loading at runtime.

---

## 8. What the findings bear on

Checked at `bf6deef`: no open question in `docs/specs/transect-client.allium` and no entry on `docs/project/open-decisions.md` names a storage engine, DuckDB, or how an engine is linked. This file invents no open question, resolves none, and recommends no storage engine, no way of linking, and no packaging choice. Below is what these findings bear on for the three nearest existing entries — and what they would bear on if the maintainer chose to raise a storage-engine or linking question.

### 8.1 Open question 6 (`docs/specs/transect-client.allium`, line 1495)

Source: `docs/specs/transect-client.allium`
> open question "6. What does establish do with local databases a previous run left in the same location?"

Neither open question 6 nor the specification names DuckDB or an on-disk format. **If DuckDB were used**, these findings bear on four aspects of reopening or handling files left by a previous run at the same location:

- **Newer client opening an older run's database file:** `v2.0.1` reads storage versions down to 64 (v0.9.x; `VERSION_NUMBER_LOWER = 64`), which is that release's range; the commitment about later releases is stated separately (Section 3.1), and DuckDB 2.0.0 preserves an existing file's storage version on open and write rather than silently upgrading it (Sections 3.1, 3.2).
- **Older client opening a file in a storage format it cannot read (downgrade or mixed-version runs):** Forward compatibility is best-effort only and broke by default at DuckDB 2.0 (`DEFAULT_STORAGE_VERSION_INFO = 69`, unreadable by pre-2.0 DuckDB; setting `STORAGE_VERSION` / `storage_compatibility_version` helps only if it selects a format the older reader supports; the quoted `IOException` is from the `v2.0.1` source, and the pre-2.0 error was not established — Sections 3.1, 3.2).
- **Uncheckpointed `.wal` files left by a crashed previous run:** DuckDB's WAL carries its own format version (`1`, `2`, `3`), and no statement was found in `docs/2.0/internals/storage.md` on whether one DuckDB version replays another version's uncheckpointed WAL (**Follow-up 19**).
- **Files outside the database file and POSIX locking:** Beyond `<db>.wal` and `<db>.tmp/`, default DuckDB settings can also read or write `~/.duckdb/` (Section 2.1, **Follow-up 18**); and if a second DuckDB copy in the same process opened the same underlying file, by any path, POSIX `fcntl(F_SETLK)` locks are per-process (**Follow-up 9**).

This file resolves nothing for open question 6.

### 8.2 Open question 15 (`docs/specs/transect-client.allium`, line 1500)

Source: `docs/specs/transect-client.allium`
> open question "15. In what form is the hand-over carried? Settled: the client pushes it to the collector."

Push to the collector is settled (2026-12-01); the form in which the hand-over is carried is undecided, and `CONTEXT.md` notes it is undecided whether a collector receives database files as stored on disk or an intermediary format. **If DuckDB were used**, these findings bear on the choice between raw on-disk files and an intermediary format:

- **If raw `.duckdb` files were pushed:** Because DuckDB forward compatibility is best-effort only and broke by default at v2.0 (storage version `69` unreadable by pre-2.0 readers — Sections 3.1, 3.2), a collector receiving raw `.duckdb` files would need to read each storage format actually sent; a newer client that preserves or explicitly writes a format the collector reads (`STORAGE_VERSION` / `storage_compatibility_version`, v1.2.0+) would not by itself require a collector upgrade. Any uncheckpointed `.wal` state would also need checkpointing or explicit handling (**Follow-up 19**).
- **If an engine-independent intermediary format were pushed** (not DuckDB's file format): DuckDB's storage-version limits would not apply to it, and it would have its own encoding and schema compatibility requirements. `docs/2.0/internals/storage.md` documents `EXPORT DATABASE` / `IMPORT DATABASE` for moving between DuckDB storage formats; whether that output serves a reader without DuckDB is not established here.

This file resolves nothing for open question 15.

### 8.3 Entry "Free-threaded wheels" (`docs/project/open-decisions.md`, lines 34–36)

Source: `docs/project/open-decisions.md`
> - **Free-threaded wheels.** Whether the release workflow also builds `cp314t` wheels for
>   free-threaded Python, which the stable ABI does not cover. Blocks: nothing; the abi3
>   wheels serve every supported CPython.

These findings bear on three points relevant to this entry (without editing `docs/project/open-decisions.md`):

- **Stable ABI status from CPython 3.15:** The entry's statement `"which the stable ABI does not cover"` remains true of `cp311-abi3` (`abi3` covers GIL-enabled CPython only, and free-threaded CPython 3.14 and 3.15+ reject `abi3` extensions) and of CPython 3.14 (`cp314-cp314t` requires version-specific wheels). However, PEP 803 (`abi3t`, `Status: Final` 2026-03-30) introduces a separate stable ABI for free-threaded CPython starting in 3.15 (`abi3t`; `abi3.abi3t` signals a build for both ABIs; this is context beyond the entry's `cp314t` question), supported by PyO3 `v0.30.1` (`abi3t-py315`) and `maturin` `v1.16.0` (Section 4.3).
- **Wheel-matrix and size multiplier (if DuckDB were bundled):** Because `maturin` builds at most one stable-ABI family per invocation, shipping GIL-enabled 3.11+ (`cp311-abi3`), free-threaded 3.14 (`cp314-cp314t`), and 3.15+ (an `abi3t` build, here assumed tagged `cp315-abi3.abi3t`) would, in that scenario, multiply the wheel build matrix across targets (**Follow-up 12**), adding wheels to store if a large native library were bundled into each (how much native compilation repeats or is reused is not established; Section 5, **Follow-up 13**).
- **Host `duckdb` on free-threaded CPython (if DuckDB were used):** At `duckdb` `2.0.1`, upstream documents that free-threaded CPython is not supported and publishes zero free-threaded wheels on PyPI (Section 4.3).

This file resolves nothing for the "Free-threaded wheels" entry.

### 8.4 If a storage-engine or linking question were raised

No open question in `docs/specs/transect-client.allium` and no entry on `docs/project/open-decisions.md` names a storage engine, DuckDB, or how an engine is linked; raising one belongs to the maintainer. **If such a question were raised and DuckDB were evaluated**, these findings would bear on:

- **Two distinct host audiences (decision 0003):** What a Python wheel (`cdylib`) can hide via linker export allowlists differs fundamentally from what a Rust library crate (`rlib`) faces inside a Rust host's single Cargo dependency graph (`SemVer` unification, `links = "duckdb"`, additive feature unification) and single static link unit (Sections 2.1, 2.2, 7).
- **Six-target and dependency-policy obligations (decisions 0005 and 0007):** C++17 cross-compilation and C++ runtime linkage (`manylinux_2_28` `GLIBCXX_3.4.24` ceiling; `musllinux` excluding `libstdc++.so.6`/`libgcc_s.so.1` from `lib_whitelist`), DuckDB 2.0's deprecation of `osx_amd64` (scheduled for removal in DuckDB 2.1), DuckDB's documented lower musl performance, and `libduckdb-sys` `download-lib` network/musl/offline-`--locked` interactions (Sections 1, 4, 5).
- **Non-symbol boundaries in one process:** Independent per-instance resource defaults (80% RAM, CPU/async threads), `malloc_trim(0)` and `DUCKDB_JE_MALLOC_CONF` on 64-bit glibc Linux, per-process POSIX `fcntl(F_SETLK)` file locking, and `~/.duckdb/` external writes (`extensions`, `stored_secrets`, `extension_repositories`) (Section 2.1).
- **Storage across versions and runs:** read ranges and default formats, reopening a previous run's files, and uncheckpointed WAL replay (Sections 3, 8.1, 8.2; **Follow-up 19**).
- **Unknowns the follow-ups could resolve:** Every question that only a build, binary inspection, or runtime test can settle — including `.dynsym` / `STB_GNU_UNIQUE` / GNU-toolchain RTTI on glibc, musl `libstdc++` grafting and two-copy co-loading, macOS `N_WEAK_DEF` elimination, Cargo/linker behavior on Rust hosts, actual wheel sizes, and CI build times — is listed in **Follow-ups 1–19**.

---

## Follow-ups

Nothing below was built, unpacked, inspected with binary tools, or measured here. Each item states what would be built or measured, and on which targets or data, if DuckDB were evaluated further.

1. **Dynamic symbol tables and `DT_NEEDED` of `_duckdb` and a bundled Rust `cdylib`:** Inspect released PyPI `duckdb` `2.0.1` `_duckdb` binaries and a minimal PyO3 `cdylib` linking `libduckdb-sys` `v1.20001.0` (`bundled` and `download-lib`) with `readelf --dyn-syms`/`readelf -d`/`nm -D` (glibc and musl Linux `x86_64`/`aarch64`) and `nm -gU`/`otool -L`/`dyld_info -exports` (macOS `x86_64`/`arm64`) to verify exact exported C/C++ symbols, `libstdc++`/`libc++` linkage, and whether `auditwheel`/`delocate` vendors extra shared libraries. Also establish which `nanobind` version the released `_duckdb` wheels were built with, and read the module's `PyModuleDef` slots. On musl, use a source-built `_duckdb` (no `musllinux` wheel is published), and build the musl `download-lib` variant from post-pin `068fca8` with `-crt-static`.
2. **glibc Linux `STB_GNU_UNIQUE` under link-time hiding and two-copy co-loading:** On glibc Linux (`x86_64`, `aarch64`), compile `libduckdb-sys` `v1.20001.0` (`bundled`) into a PyO3 `cdylib`, inspect `.dynsym` (`readelf -Ws`) for surviving `STB_GNU_UNIQUE` entries first under `rustc`'s default `--version-script` (`local: *;`) and then, as a separate build, with `--exclude-libs ALL` added, load the `cdylib` in the same Python process as PyPI `duckdb` `2.0.1` (and a different DuckDB version, e.g., `1.5.x`) in both import orders (plus under `sys.setdlopenflags(os.RTLD_GLOBAL)` and via `adbc_driver_duckdb`), and observe how exceptions and `typeid` of same-named `duckdb::` types match across the two copies. Record whether the statement's "GNU toolchain" scope covers `_duckdb` as built with `clang++` against `libstdc++`. Repeat the co-load with the repaired dynamic-`libduckdb` wheel (Section 7, Meaning 2). In every co-load here and in Follow-ups 3–5, record which copy served each call and weak or unique definition (version-distinguishable calls or loader binding traces); a successful import alone does not show it.
3. **musl Linux `STB_GNU_UNIQUE` and two-copy co-loading:** On musl Linux (`x86_64`, `aarch64`, e.g., Alpine `python:3.11-alpine`), verify whether two `RTLD_LOCAL` shared objects carrying identically named `STB_GNU_UNIQUE` symbols bind independently, and run the two-copy Python co-loading test against a source-built `duckdb` `2.0.1`, including a repaired dynamic-`libduckdb` musl wheel built from post-pin `068fca8` with `-crt-static`. Also observe how exceptions and `typeid` of same-named types match across the two copies on musl; the glibc manual's GNU-toolchain statement was not established for musl.
4. **macOS CPython `dlopen` default scope:** On macOS (`x86_64`, `arm64`) across CPython 3.11–3.15, check `sys.getdlopenflags()` and test whether exported symbols and `N_WEAK_DEF` symbols in an imported extension (`_duckdb`) are visible via `dlsym(RTLD_DEFAULT, ...)` and coalesced with a second imported extension module.
5. **macOS `N_WEAK_DEF` elimination under `rustc`'s `-exported_symbols_list`:** On macOS (`x86_64`, `arm64`), inspect a PyO3 `cdylib` linking `libduckdb-sys` (`bundled`) with `nm -gU`, `dyld_info -exports`, and `-C link-arg=-Wl,-no_weak_exports` to record which `N_WEAK_DEF` symbols, if any, remain exported, then run the two-copy co-loading test with PyPI `duckdb` in both import orders. Compare the default build and the `-no_weak_exports` build separately, and repeat the co-load with the `delocate`-repaired dynamic wheel.
6. **Rust `bin` exports, Cargo diagnostics, and musl `crt-static`:** (a) Run `rustc --print cfg` on `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` to confirm default `crt-static`; (b) inspect `.dynsym` / Mach-O exports of a default Rust `bin` statically linking `libduckdb-sys` (`bundled`) on all six targets, list its dynamic dependencies (`readelf -d`, `otool -L`), and check `DT_NEEDED` and `PT_INTERP` (`readelf -d`, `readelf -l`) of a `+crt-static` musl `bin`; (c) run `cargo generate-lockfile` on minimal fixture workspaces (`~1.10506` vs `~1.20001`, `libduckdb-sys` `0.10.2` with `1.20001.0`, synthetic second `links = "duckdb"`, mixed `bundled` + `download-lib` / `loadable-extension`) to capture resolver diagnostics (version and `links` conflicts), then build the graphs that resolve and record the enabled features, the `build.rs` branch taken, the link mode and the C API call path; (d) link two static DuckDB copies of different versions into one Rust `bin` on all six targets — with default visibility, with one copy hidden, and with one copy's symbols renamed or localised — and record linker diagnostics and which definitions each reference binds to; (e) build a Rust host `bin` containing one DuckDB version that loads at run time a separately built plugin carrying another, on glibc, dynamically linked musl and macOS, and record which version serves each side's calls (a fully static musl `bin` cannot `dlopen`).
7. **Linux wheel auditing (`manylinux_2_28` and `musllinux_1_2`):** On `x86_64` and `aarch64` glibc and musl Linux, build a PyO3 `cdylib` wheel linking `libduckdb-sys` (`bundled`) and run `auditwheel show` and `maturin build --auditwheel check`, then separately repair the wheel (`maturin build --auditwheel repair`) and inspect the rebuilt wheel, to verify `GLIBCXX_*`/`CXXABI_*`/`GCC_*` symbol-version compliance on `manylinux_2_28`, whether `libstdc++.so.6`/`libgcc_s.so.1` are grafted on `musllinux_1_2`, and whether `CXXSTDLIB_STATIC=1` builds and loads cleanly on musl.
8. **Resource contention with two active DuckDB instances:** On all six targets, measure RSS, `duckdb_je_` arena behavior and glibc `malloc_trim(0)` interaction (64-bit glibc Linux), spawned thread counts (`threads` + `async_threads`), and query latency when PyPI `duckdb` (on musl, a source-built `duckdb` `2.0.1`) and a second embedded DuckDB instance run concurrently under default vs explicitly bounded settings.
9. **Same-file POSIX `fcntl(F_SETLK)` behavior across two copies:** On glibc Linux, musl Linux, and macOS, test what happens when two separate DuckDB copies in one process (separate `DBInstanceCache`s) open the same underlying `.duckdb` file (by one path and by aliases) and one closes its handle while the other writes, with an independent process probing the lock before and after the close.
10. **Loadable extension symbol resolution and `PRAGMA platform;`:** On all six targets, run `PRAGMA platform;` in released `duckdb` `2.0.1` wheels (and source-built musl) and test loading both `CPP` (`EXTENSION_STATIC_BUILD=1` and `=0`) and `C_STRUCT` extensions when two DuckDB copies of different versions live in one process, first loading each extension into its version-matched copy alone as a baseline, so a footer rejection is not read as a symbol-resolution result, and recording which copy served each call.
11. **Hidden-symbol DSO link failure (`zstd-rs#363` pattern):** On glibc and musl Linux (`x86_64`, `aarch64`), link a Rust `bin` against both a hidden-symbol bundled archive and a DSO dynamically depending on the same symbol name to observe whether `ld` fails with `hidden symbol ... is referenced by DSO`.
12. **`maturin` `v1.16.0` + `pyo3` `v0.30.1` wheel matrix (`abi3` / `cp314t` / `abi3t`):** Across all six targets, build a test C++-linking PyO3 wheel with `abi3-py311`, `cp314-cp314t`, and `abi3t-py315` (alone and with `abi3-py311`), recording separately the PyO3 features enabled, emitted wheel tags, installation, and successful native import on CPython 3.11, 3.14t, 3.15 (GIL-enabled), and 3.15t.
13. **Build times, peak RAM, and compiled binary/wheel sizes:** Across all six targets (including CI runner constraints such as `release-pypi.yml`'s 45-minute timeout and no `sccache`), build `libduckdb-sys` `v1.20001.0` (`bundled`, `extensions-full`, and `bundled-cmake` from checkout) and `duckdb_static` (with/without `SMALLER_BINARY`) into a PyO3 wheel and a Rust binary, measuring clean/cached compile time, peak memory, stripped/unstripped `.so`/`.dylib` size, and `.whl` size.
14. **Unpacked size of `duckdb.tar.gz`:** Unpack `crates/libduckdb-sys/duckdb.tar.gz` at `v1.20001.0` to measure unpacked byte size and `manifest.json` translation-unit counts per feature set.
15. **`pg_duckdb` `ReleaseStatic` dual-extension check:** On Linux and macOS, test loading `pg_duckdb` `v1.2.2` (`ReleaseStatic`, which keeps `-fvisibility=default`) alongside a second DuckDB-embedding PostgreSQL extension to check C++ symbol interposition.
16. **`duckdb-sqlite` / `duckdb-mysql` exports and `sqlite_scanner` alongside CPython `sqlite3`:** On glibc Linux, musl Linux, and macOS, inspect the exports of the released `sqlite_scanner` and `mysql_scanner` binaries (including C symbols from `sqlite3.c`), and test whether loading DuckDB's `sqlite_scanner` in a Python process that also imports `sqlite3` exhibits symbol interposition or split POSIX open-file lists when both open the same SQLite file.
17. **Issue-tracker audit of PyO3+`duckdb` repositories:** Inspect the GitHub issue trackers and build scripts of `pathwaycom/pathway`, `stac-utils/rustac-py`, `chunkhound/chunkhound`, `cofin/vertebra`, `opendbpylot`, and `veloq-pytorch-query` for any documented coexistence issues with Python's `duckdb` package outside their `Cargo.toml` manifests; separately, inspect any published artifacts for their linkage and runtime library lookup.
18. **External-directory access under `enable_external_access` and per-location settings:** On all six targets, trace file and environment access to `~/.duckdb/stored_secrets`, `~/.duckdb/extension_repositories`, and `~/.duckdb/extensions/` under `enable_external_access = false` and each per-location setting, set both before and after first secret use (including `CREATE PERSISTENT SECRET`).
19. **WAL replay across versions:** From a checkpointed base file in a format both versions read, commit known rows, leave an uncheckpointed WAL by killing the writer, then open copies with the same version (recovery control) and with a different version, older and newer (e.g. `1.5.x` and `2.0.1`), and record errors and whether the committed rows are present.

---

## Leads that did not hold

Every lead from the author's initial memory that primary sources refuted or materially qualified:

1. **DuckDB amalgamation (`duckdb.cpp`/`duckdb.hpp`) and `libduckdb-sys` compiling one amalgamated file:** Refuted at `v2.0.1`. Upstream removed the amalgamation build in DuckDB 2.0 (PR `duckdb#22217`); `libduckdb-src.zip` holds only four C headers. `libduckdb-sys` `v1.20001.0` (`scripts/upgrade.py`) instead packages per-directory unity files (`ub_<dir>.cpp`) plus non-unity sources via `scripts/package_build.py` and `duckdb/manifest.json` (Groups A, B).
2. **`duckdb` Python wheels being per-CPython-version (not `abi3`), built with `pybind11`, with free-threaded wheels:** All three refuted at `duckdb` `2.0.1`. `duckdb-python` `v2.0.1` uses `nanobind>=3.0` (not `pybind11`), ships 7 `cp312-abi3` wheels alongside 7 `cp311-cp311` wheels (`duckdb-python#672`, `#673`), ships zero free-threaded wheels (`#110` removed `3.14t`; docs state free-threaded CPython is unsupported), and ships zero `musllinux` wheels (Group C).
3. **Linux Python wheels using `linux_amd64_gcc4`:** Retired in DuckDB `v1.3.0` (`duckdb#16956`, 2025-04-14) on the move to `manylinux_2_28`; legacy C++ ABI builds now fail at compile time in `platform.hpp` (Group C).
4. **C++ loadable extensions resolving DuckDB symbols from the loading binary:** Qualified. While `EXTENSION_STATIC_BUILD=0` leaves symbols unresolved, DuckDB's main distributed C++ loadable extension mode (`EXTENSION_STATIC_BUILD=1`) statically links `duckdb_static` into each extension binary specifically because DuckDB may be loaded with `RTLD_LOCAL` (`extension_build_tools.cmake`, `duckdb#3783`, `#12682`). Also, only v1 `C_STRUCT` extensions match on C API semver; `C_STRUCT_UNSTABLE` (including all C API v2 extensions) requires an exact DuckDB version match (Group B).
5. **`extension_directory` and `home_directory`:** Qualified. `extension_directory` (singular) is deprecated in DuckDB 2.0 in favour of `extension_directories` (`VARCHAR[]`), and `home_directory` has **no effect** on extension or persistent secret locations (Group B).
6. **Storage format reading from v0.10 on with "best effort" forward compatibility:** Qualified. Backward compatibility reads back to **v0.9.x** (`VERSION_NUMBER_LOWER = 64`), and while forward compatibility is worded "best effort", DuckDB 2.0 changed the default storage version for new files to `69` (`v2.0.0`), which pre-2.0 DuckDB cannot read; `STORAGE_VERSION` / `storage_compatibility_version` helps only if it selects a format that reader supports (Group B).
7. **DuckDB's bundled jemalloc replacing system `malloc`, and `libduckdb-sys` `bundled` skipping jemalloc:** Qualified. Despite the opening sentence of `docs/2.0/internals/jemalloc.md`, core source (`allocator_jemalloc.cpp`, `third_party/jemalloc/README.md`, `CMakeLists.txt`) shows jemalloc is prefixed `duckdb_je_` (`--without-export`), does not replace global `malloc`, and leaves `OVERRIDE_NEW_DELETE=FALSE` (and is absent on macOS, Windows, and musl). In `libduckdb-sys`, `bundled` skips jemalloc at `v1.20001.0`, but PR #968 (`068fca8`, 2026-11-26, post-pin) added jemalloc to `build_bundled_cc.rs` on 64-bit non-musl Linux (Groups A, B).
8. **Cargo keeping one version per SemVer-compatible range "unless forced":** Refuted (`rust-lang/cargo` `3acc79c`, `resolver.md`). Cargo errors on conflicting SemVer-compatible requirements and cannot be forced to keep two SemVer-compatible copies of one package; `links = "duckdb"` blocks SemVer-incompatible duplicates only where both packages declare it (Section 2.2) (Group A).
9. **`dlopen` defaulting to `RTLD_LOCAL` everywhere, and `STB_GNU_UNIQUE` binding globally on all Linux targets:** Both qualified. On macOS, `dlopen(3)` (`dyld-1378`) defaults to **`RTLD_GLOBAL`** (not `RTLD_LOCAL`), so CPython's `RTLD_NOW`-only call does not set `RTLD_LOCAL` on macOS. On musl (`v1.2.6`), `STB_GNU_UNIQUE` is treated like `STB_GLOBAL`/`STB_WEAK` with no separate cross-`RTLD_LOCAL` table. Also, `DYLD_FORCE_FLAT_NAMESPACE` is absent from `dyld-1378` (Group D).
10. **`rustc` `cdylib` exporting only `#[no_mangle]` symbols:** Partially incomplete. `rustc` (`1.100.1`, `link.rs`) also exports symbols from a native static library when `NativeLibKind::Static { export_symbols: Some(true), .. }` is set (Group D).
11. **`musllinux` allowing "only libc":** Qualified. `auditwheel-6.8.2` (`musllinux-policy.json`) excludes `libstdc++.so.6` and `libgcc_s.so.1` from `lib_whitelist`, but its whitelist is `["libc.so", "libz.so.1"]` (with 31 blacklisted `libz` symbols), not `libc.so` alone (Group D).
12. **Free-threaded Python having no stable ABI:** True through 3.14, superseded in 3.15. PEP 803 (`abi3t`) reached `Status: Final` (2026-03-30) targeting Python 3.15 and is supported in PyO3 `v0.30.1` (`abi3t-py315`) and maturin `v1.16.0`; PEP 809 (`abi2026`) is `Withdrawn` (Group D).
13. **Comparable leads that differed from memory:** `grpcio` `v1.86.0` does not use `BORINGSSL_PREFIX` in Python's `setup.py` (it uses `-fvisibility=hidden` + `cygrpc_exports.lds` / `-exported_symbol`); `psycopg` `3.3.9` no longer warns of `libssl` segfaults on `psycopg[binary]`; `mpi4py` `4.1.2` now ships `cp310-abi3` ABI-agnostic wheels (still not bundling MPI); `libgit2-sys` probes system `libgit2` first and falls back to vendoring (not vendored-by-default); SQLite's `compile.html` does not document `SQLITE_PRIVATE` or any symbol-renaming macro; `duckdb-go-bindings` moved static archives out of git to `go.duckdb.org`; only `duckdb-postgres` (not `duckdb-sqlite` or `duckdb-mysql`) sets `-Wl,-Bsymbolic`; and `paradedb/pg_analytics` is discontinued/archived (Groups E, F).

---

## Candidates not examined

Every candidate checked and omitted (with where was looked), plus areas where no primary source stated a rationale:

- **Python packages with no author statement found on colliding with a second copy in one process (Group E):** `h5py` (`3.16.0`: checked `docs/build.rst`, `docs/faq.rst`; Windows `delvewheel` thread `h5py#2184` cited under C2), `pysqlite3` / `pysqlite3-binary` (`0.6.2`: `README.md`, `setup.py`, GitHub search), `sqlean.py` (`3.54.1.0`: `setup.py`, PyPI metadata, GitHub search), `Pillow` (`13.0.0`: `building-from-source.rst`, GitHub search), `polars` (`2.2.0`) and `pydantic-core` (`2.50.5`: PyPI metadata, GitHub searches), `chDB` (`4.5.1`), `kuzu` (`0.11.3`), `lancedb`, and `datafusion-python` (`55.0.0`: PyPI metadata, GitHub searches).
- **Rust `-sys` crates and DuckDB-adjacent repos omitted from main comparables (Group F):** `pq-sys` (`v0.7.10`: `README.md` states no rationale for system-default or two copies), `curl-sys` (`curl-sys-0.4.91`: `README.md` silent; `rusqlite#1329`'s claim about `-fvisibility=hidden` in `curl-sys/build.rs` is **Unverified**), `librocksdb-sys` (`v0.25.0`: `README.md` and `Cargo.toml` silent on build times/sizes/two copies), and `alitrack/duckdb_fdw` (mentioned in `pg_duckdb#554`; repo not fetched).
- **Remaining DuckDB `third_party/` directories and branches (Groups A, B, C):** 17 remaining `third_party/` subdirectories (including `fsst`, for which only the CMake visibility preset was read, and `httplib`, for which no namespace result is reported) beyond `fmt`, `re2`, `zstd`, `jemalloc`, `mbedtls`, `miniz`, `yyjson`, `utf8proc`, and `hyperloglog` (including extension-vendored libraries such as `snappy`, `thrift`, `lz4`, `brotli`, and `roaring`) were not individually checked for namespace wrapping; `duckdb-rs` `v1.4-andium` LTS, `duckdb-neo` internals, `extension-template-rs`, PyPI `duckdb` versions other than `2.0.1`, `duckdb-r` CRAN size-limit docs / `reticulate` discussions, and `pyarrow`/`libstdc++` reports outside `duckdb/*` were not examined.
- **Explicit "No stated rationale found" gaps:** Why `libduckdb` and `libduckdb-sys` `bundled` omit `-fvisibility=hidden` / symbol prefixes (`duckdb#27511` had 0 comments; 28 `duckdb-rs` searches found no thread on dual-DuckDB PyO3 hosting); why `duckdb-python` statically links `duckdb_static` into `_duckdb` and omits `musllinux` wheels; why CPython omits `RTLD_LOCAL` from `_Py_DLOPEN_FLAGS`; why musl lacks `RTLD_DEEPBIND` and a `STB_GNU_UNIQUE` table; why `musllinux` excludes `libstdc++.so.6` and `libgcc_s.so.1` from `lib_whitelist`; and why `duckdb-sqlite`/`duckdb-mysql` do not set `-Wl,-Bsymbolic`.
