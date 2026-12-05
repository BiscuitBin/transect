# 28: Research how other languages reach a Rust core

**Status:** handed back on 2026-12-05: findings and analysis in the research file, no route or next language chosen; pushed and opened as pull request #26 at the maintainer's request

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see the routes by which a client in another language can reuse a Rust core, what projects with a Rust core and clients in several languages chose, and why, before a third host language is considered. This ticket delivers findings. It recommends no route, names no next language, does not edit the specification and adds no code.

The maintainer wrote the idea down on 2026-12-02, in `notes.md` at the repository root, as text that was never committed and is no longer there, so the second paragraph of its first note is quoted here in full, as written; its "Also" follows the paragraph ticket 27 quotes, on why the core is in Rust: "Also, building the core in rust will allow us to reuse it across other languages."

Where this sits. The specification proposes, under "Scope", one behaviour for the Rust client and the Python client, and names the two where they differ, such as a block that is a `with` statement in Python and a guard or a closure scope in Rust. It says nothing about a third language, and its "Excludes" block does not mention one.

What the repository says today. Check each before relying on it:

- **Three crates, one direction.** `transectpy` depends on `transect`, which depends on `libtransect`; PyO3 appears only in `crates/transectpy`; behaviour lives in the core, and a binding translates it (decision 0003). Under "What would reopen this", that decision says: "A third host language, which would add a sibling of `transectpy` rather than change the direction."
- **One version.** Every crate and the wheel share one version (decision 0006). Under "What would reopen this", it names "A crate with an independent consumer and release rhythm, such as a core used by another product."
- **Unsafe code and panics.** Unsafe code is forbidden in every crate, and the panic family is rejected outside tests, through the lint tables (decision 0004).
- **One behaviour for Rust and Python.** It is standing guidance from the maintainer (`CONTEXT.md`, "Standing guidance from the maintainer").
- **The brief.** `rough_ideas.md` says "Python is the first target; other languages follow", and lists, in the paragraph of "Open questions" that begins "Not yet discussed": "how other languages share the Rust core (bindings versus thin clients that write the log format)".

What to investigate:

- **The routes.** At least these four: a binding crate per language, as decision 0003 foresees; a C ABI that each language calls through its own foreign-function interface; a tool that generates bindings for several languages from one description; and a thin client in each language that works without the core, which the brief calls "thin clients that write the log format". The brief was written before the specification, which names no log format. Add any other route the sources show.
- **What comparable projects chose.** Projects with a core in Rust, or in another compiled language, and clients in several languages: which route each took, whether it changed route later, and the stated why.
- **What each route costs.** As the sources state it: keeping one behaviour across languages; packaging and distribution per language and per target; how each language's threading and async model meets the core's, and what the core must not assume; errors and panics at the boundary, and where a route meets the ban on unsafe code, given decision 0004; and versioning, given decision 0006.
- **What a route asks of the core.** Whether any route constrains the core's own interface, or that of the Rust client through which decision 0003 has a binding reach the core, such as a C-compatible surface or no generics at the boundary, so that the constraint is known before the core is designed. Report it. Do not propose an interface.
- **A thin client that skips the core.** What is known about clients that reimplement a format instead of binding a core: the stated why of the projects that chose it, what they say it gave them, where behaviour drifted, and what the projects did about it.

Where to start: decision 0003 and decision 0006 under `docs/decisions/`, each under "What would reopen this", and decision 0004 under "Decision". `rough_ideas.md`, "Open questions", the paragraph that begins "Not yet discussed". On one behaviour for two clients: `research/19-a-second-strict-fake-core.md` and `research/22-a-client-handle-shared-between-threads-or-tasks.md`, each under "One behaviour for both clients", and `research/16-client-shape-and-failure-posture.md`: under "Fit", constraint K1 and "Guard values and closure scopes (D1 to D4)", and under "Verdicts on the agent's claims", "Claim 2: the scoping claim".

Related open questions: none, at the time of writing. No open question in the specification and no entry on `docs/project/open-decisions.md` is about a third host language, and this ticket invents none; check both before relying on that. Decisions 0003 and 0006 each name a condition that would reopen them; the research file says what the findings bear on for each, and reopens neither.

**Research file:** `research/28-how-other-languages-reach-a-rust-core.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs. A fit that rests on an Inferred step only informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the project's own authors?
2. Is a project's route given as its current one without a source read now, or a change of route missed?
3. Does each fit argument face the differences: a library inside the host's process, a write that never fails and never blocks, one behaviour for Rust and Python, which the guidance does not extend to a third language, one version for every crate, and unsafe code forbidden in every crate?
4. Does the file recommend or imply a route, a next language or an interface for the core or for the Rust client?

- [x] Each route, what comparable projects chose, what each route costs, what it asks of the core and the thin client that skips the core are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [x] At least one comparable that chose otherwise, a client written again in each language among them, is recorded with its why, and so is each change of route that was found
- [x] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; none is measured here
- [x] The file says what the findings bear on for decisions 0003 and 0006, reopens neither, and recommends no route and no next language
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

The work is in `research/28-how-other-languages-reach-a-rust-core.md`, beside the issues folder. This section summarises it. No route is recommended, no next language is named, no interface is proposed, no decision is reopened, no open question is resolved, the specification is not edited, and no code is added.

### Findings

The research file has four parts.

- **What the repository says today**, checked against the worktree at `bf6deef`: decision 0003 (three crates, one direction; sibling of `transectpy` as reopening condition), decision 0006 (one version for every workspace crate and the Python wheel), decision 0004 (`unsafe_code = "forbid"` in workspace and binding crate; panic family rejected outside tests; `crates/transectpy/src/lib.rs` proves only `#[pymodule]` at `Cargo.lock`'s `pyo3` 0.30.1; workspace is edition 2024 on pinned Rust 1.99.1 while A6 reads stable 1.100.1), standing guidance and specification scope ("One behaviour for Rust and Python", with no third language named and no related open question), `rough_ideas.md` versus `PrivateOnDiskForm` and open question 15 (leaving no published on-disk or wire format for a thin client today), decision 0007's six Linux/macOS targets, and the earlier findings in research 16, 19 and 22.
- **A survey**, 28 sections in three groups, summarised in one neutral "Routes at a glance" table covering six routes on equal terms (binding crate per language, C ABI, bindings generator from one description, WebAssembly, local sidecar/daemon, and thin client written again in each language):
  - *Binding crates and C ABIs (A1 to A11):* PyO3 (`v0.30.1`), napi-rs (`3.16.3`), JVM (`jni` `v0.22.4` and JEP 454), Go (`cgo` `go1.27.4` and `purego` `v0.11.3`), `cbindgen` (`0.29.4`), Rust's C ABI rules (Rust `1.100.1`, edition 2024, plus `1.99.1` compiler source and RFC 3325 / RFC 2945), Polars, Apache OpenDAL, Temporal (`temporalio/sdk-rust`), Datadog `libdatadog` and `libsignal`.
  - *Generators and WebAssembly (B1 to B8):* UniFFI (`v0.33.0`), Diplomat (`v0.17.0`), `wasm-bindgen` (`0.2.130`), the WebAssembly Component Model / WIT / `wit-bindgen` (`v0.64.0`), Mozilla `application-services`, Glean (`v71.2.0` and earlier `v44.2.0`), ICU4X (`icu@2.4.0`) and `matrix-rust-sdk` (`matrix-sdk-0.20.0`).
  - *Clients written again, thin clients, drift and changes of route (C1 to C9):* Glean.js (`5.1.0`), OpenTelemetry language SDKs (`v1.63.0` and open 2026 PR #3744), Prometheus client libraries, Kafka (`librdkafka` wrappers beside native clients), gRPC (C# and Node.js leaving the C core), Apache Arrow, Prisma ORM (sidecar `binary` -> Node-API `library` -> TypeScript execution + Rust/Wasm query compiler), Unleash (native SDKs -> `yggdrasil` for four languages while Go/Node stay native) and Statsig Server Core (native SDKs -> Rust core wrappers).
  - Cross-cutting sections then report stated costs across all five dimensions, what each route asks of the export crate as each tool states it, thin clients that skip the core (stated whys, author-stated drift separated from intentional differences and feature gaps, and responses), comparables that chose otherwise (including gRPC C# and Prisma leaving native cores with stated whys, plus OpenTelemetry, Prometheus, Glean.js, Kafka native, Arrow separate implementations, and Temporal Go/Java), 14 changes of route, 14 leads that did not hold, and leads not examined.
- **Fit, route by route**, weighing all six routes symmetrically against all five differences (in-process library; write that never fails and never blocks; one behaviour for Rust and Python, not extended to a third language; one version for every crate; `unsafe_code = "forbid"` in every crate). Every route carries the verdict **informs** (none **justifies**), and every leaning from `CONTEXT.md` (Kubernetes pods, DuckDB) is labelled as a leaning.
- **Follow-ups and bearing:** seven measurement-only follow-ups (none measured here), each with what would be measured and on what data (PyO3 macros beyond `#[pymodule]`, macro-emitted `unsafe` and pedantic clippy lints in other routes, per-write boundary latency/allocations, panic survival/cleanup, packaging and container compatibility on decision 0007's six targets, free-threaded CPython/Go concurrency, and background writer thread interaction across runtimes); and what the findings bear on for decisions 0003, 0006, 0004, `rough_ideas.md` and `CONTEXT.md`, reopening none.

Every blockquote (158 across 102 distinct links) was checked by machine character for character against the saved text of its `Source:` URL, with a passing negative control.

### Adversarial review

- **Authors and surveyors.** Planning, setup, preflight and launching the three survey subagents ran on Claude Fable 5.2; survey verification, `head.md` drafting and the `blog.mozilla.org` archive dialog ran on Claude Sonnet 5.5; condensing, drafting, applying all review fixes, writing Fit/Follow-ups/Bearing and this hand-back ran on Gemini 4 Neon (High). The three survey subagents ran on Claude Opus 5.5.
- **Reviewers and why.** Both Codex (`codex-cli 0.172.0`, read-only sandbox with live web search, default reasoning effort) and Antigravity (`agy 1.5.23`, default mode, fenced in scratch copies outside the worktree with writes denied and `command(curl *)` allowed; SHA-256 hashes verified unchanged before and after every run) were used across the ticket, with zero author-reviewer model overlap:
  - *Sources lens (all 4 rounds):* Codex `gpt-6-astra`. Despite preflight failing on GitHub issue comments and docs.rs, in the full reviews `gpt-6-astra` opened every valid cited `Source:` URL (99/101 explicit URLs in KM1 R1; 108/109 in KM1 R2; 113/114 in KM2 R1 and KM2 R2; only the embedded `crates.io/crates/opendal` URL inside a blockquote returned 403/404).
  - *Reasoning lens:* Codex `gpt-6.2-sol` at KM1 R1 (opened 96/96 explicit web citations); fenced `agy` `gemini-4-hydrogen-high` at KM1 R2 (conversation `2802c33d-91aa-4266-bf35-0f31a4f8bb36`, 4 scratch files verified unchanged), KM2 R1 (`0c9661a8-0d00-4274-b56d-220da05d2dcc`, 18 scratch files verified unchanged) and KM2 R2 (`c119f4b3-cff2-431e-bec5-8a50e875cfdf`, 21 scratch files including local decisions, spec and earlier research files verified unchanged).
  - *Quota fallbacks at KM1 R1:* `agy --model gemini-4-carbon-high` hit an individual 429 quota limit (`5cce5a17-db05-417b-86d6-be056da3dc0e`) and `agy --model claude-opus-5-5-high` hit a third-party 429 quota limit after 7m29s (`1eb8ff65-f199-4cfe-aa46-3bcfb11d6391`; scratch files verified unchanged). Because Codex Astra and Codex Sol both achieved complete link coverage in KM1 R1, KM1 R1 proceeded to triage and `agy` `gemini-4-hydrogen-high` took the reasoning lens for all three remaining rounds.
- **Preflight.** Recorded in `ai_tmp/client-spec-review/28/preflight/NOTES.md` (testing four link classes on Codex `gpt-6-astra`, `agy` `gemini-4-neon-high` and `agy` `gemini-4-carbon-high`).
- **Triage.** Every round was triaged independently by a fresh read-only Claude Code CLI session on Claude Opus 5.5 (`claude-opus-5-5`), independent of both the Neon author and all Codex/`agy` reviewers. Each triager fetched primary sources itself via read-only `curl`/`gh api` (never fetching `blog.mozilla.org`). The author then refetched every new or modified source into its own manifests under `ai_tmp/client-spec-research/28/` and re-ran the machine checks and `just check-docs`.
- **Rounds by commit.**
  - *First key moment* (findings only, before Fit/Follow-ups/Bearing): round 1 reviewed `9775e0a`, fixes in `c5abb18`; round 2 reviewed `c5abb18`, fixes in `77754b2`.
  - *Analysis added:* `7c08527`.
  - *Second key moment* (whole file): round 1 reviewed `7c08527`, fixes in `c67563e`; round 2 reviewed `c67563e`, fixes in `7e52fe1` (not reviewed again).
- **Coverage.**
  - *KM1 R1:* Codex `gpt-6-astra` (S) opened 99/101 explicit URLs (133/134 blockquotes exact; caught broken `/pull/1152`); Codex `gpt-6.2-sol` (R) opened 96/96 explicit web citations.
  - *KM1 R2:* Codex `gpt-6-astra` (S) opened all 99 `Source:` URLs (108/109 explicit URLs; 146/146 blockquotes exact); `agy` `gemini-4-hydrogen-high` (R) opened 44/103 explicit links plus unlinked repo files.
  - *KM2 R1:* Codex `gpt-6-astra` (S) opened 113/114 explicit URLs (153/153 blockquotes matched); `agy` `gemini-4-hydrogen-high` (R) opened 105/114 explicit URLs plus local repo files.
  - *KM2 R2:* Both Codex `gpt-6-astra` (S) and `agy` `gemini-4-hydrogen-high` (R) opened 113/114 explicit URLs and matched all 156/156 blockquotes verbatim.

**Every finding and suspicion.** 50 numbered findings across 4 rounds (all 50 judged Valid or Valid in part; 0 Invalid; 0 Out of scope) plus suspicions (1 promoted to a fix: ADR-0010 implementation status; 1 valid pin note: Prisma 8 RC; rest invalid or no action). `S` = Sources (`gpt-6-astra`), `R` = Reasoning (`gpt-6.2-sol` in 1,1; `gemini-4-hydrogen-high` in 1,2 / 2,1 / 2,2).

| Moment, round | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1, 1 | S1, R3 | A6 misses RFC 3325's `unsafe_code` rule on unsafe attributes | Valid | Quoted RFC 3325 and Rust 1.99.1 `safety.rs`; separated 3 cases (`builtin.rs` for safe `extern "C"`, macro case Unverified) |
| 1, 1 | S2, R1 | B6 Glean 100-task dispatcher limit is pre-init only; panic join scope | Valid in part | Corrected to `GLOBAL_DISPATCHER_LIMIT = 1,000,000` pre-init, unbounded after init; `WorkerPanic` at `shutdown()`/`kill()` |
| 1, 1 | S3 | A1 overstates free-threaded Python needing `abi3t` | Valid | Added `cp314t` version-specific wheel option and `building-and-distribution.md` quote |
| 1, 1 | S4, R4 | A1 states `Send + Sync` and error newtype as unconditional | Valid | Added `#[pyclass(unsendable)]` opt-out + costs and `map_err` strategy with quotes |
| 1, 1 | S5 | B5 omits stated reason desktop keeps native implementations | Valid | Quoted `components-strategy.md` lines 48–49 in B5 and closing summary |
| 1, 1 | S6, R7 | A7 cites `/pull/1152` instead of `/issues/1152` and drops Inferred on 1.0.0 | Valid; valid in part | Fixed URL to `/issues/1152`, verified `v0.22.4` -> `v1.0.0` `savvy` tags, kept Inferred link, fixed line 1511 |
| 1, 1 | R2 | C ABI summary makes panic-wrapping universal | Valid | Scoped per adopter (`libdatadog` warning + exemption, `libsignal`, `yggdrasilffi` unchecked) |
| 1, 1 | R5 | Table equates binding crate with decision 0003's sibling path | Valid in part | Added recorded dependency path and noted no separate Rust-client path was searched for |
| 1, 1 | R6 | OpenTelemetry 2026 experiment listed under drift replacements | Valid in part | Moved to separate "*Not a response to drift:*" note |
| 1, 1 | R8 | Arrow classified as zero native binaries despite Java JNI | Valid in part | Quoted Arrow `status.rst` Java JNI Datasets; scoped verified native-free list to C1, C4, C5 |
| 1, 1 | R9 | Thin-client summary makes published contract mandatory | Valid in part | Reworded to report what surveyed projects wrote against without implying a requirement |
| 1, 1 | R10 | Versioning summary mixes verified units (Glean bundle, Statsig foreign) | Valid | Listed exact verified unit per project |
| 1, 1 | R11 | Sidecar tested more lightly; Prisma OS/OpenSSL over-attributed | Valid | Quoted Prisma v6 engine docs for sidecar -> library move; added symmetric Unverified sidecar bullets |
| 1, 1 | R12 | Glean chronology broadens C# removal and omits `glean-sym` | Valid in part | Narrowed C# wording; added experimental `glean-sym` under "Recorded for completeness" |
| 1, 1 | R13 | B3 misses `wasm-bindgen` exact schema-version match | Valid | Quoted `crates/cli-support/src/wit/mod.rs` and added to Versioning |
| 1, 1 | suspicions | A7 exact-URL claim; Prisma 8.0.0-rc.40; `blog.mozilla.org`/pins | 1 valid in part; 1 valid; rest no edit | Re-fetched `/issues/1152` and re-ran checks; added Prisma 8 RC pin note in C intro |
| 1, 2 | S1 | B1 omits UniFFI `interface`/object errors | Valid | Quoted `types/errors.md` and updated "What each route asks" |
| 1, 2 | S2 | Intentional differences / feature gaps labelled as drift | Valid | Split Glean.js, Kafka and gRPC-JS under "Stated differences and feature gaps"; quoted Glean.js PR #9 |
| 1, 2 | S3 | `libsignal` placed under drift responses despite no stated rationale | Valid | Moved `libsignal` to "*No stated reason found:*"; stated `application-services` reason (duplicate logic) |
| 1, 2 | S4 | B1 turns Cargo SemVer compatibility into exact single version | Valid | Updated B1 and Versioning to SemVer-compatible UniFFI version |
| 1, 2 | R1 | Binding crate tested more lightly (Prisma `library`, Statsig latency, `jni`/`libsignal` `unsafe`) | Valid in part | Added C7 `library` to table/costs, Statsig maintenance quote, `r-polars` breaking changes, `jni`/`libsignal` `unsafe` cases; excluded third-party Deno quote |
| 1, 2 | R2 | Row 1 machinery column misclassifies UniFFI adopters and contradicts A10/A7 | Valid | Corrected Row 1 paths (`A7`/`A8`/`A9`, `libdd-ffe` `pyo3` feature quote in A10, `C8`/`C9`/`A11` Unverified) |
| 1, 2 | R3 | Costs summary claims Prometheus ships with no native binaries | Valid | Scoped native-free list to C1, C4, C5 and marked C3 packaging unread |
| 1, 2 | R4 | Causal over-joins on Unleash Wasm and `purego` / OpenDAL PR #8513 | Valid in part | Separated Unleash's general Wasm quote from Component Model; noted `purego` Tier 2 note 3 and PR #8513's own wording |
| 1, 2 | R5 | Constraints omitted in A9, B7, C8, A7–B8 | Valid in part | Added Temporal long-lived worker & `.NET` sync quotes, ICU4X 4 clippy lints & memory-safety quote, Unleash Go dismissal quote, and Unverified constraint notes |
| 1, 2 | R6 | Body/summary inconsistencies (A6 Unverified, maturin, Glean.js 2.0.5, `magnus` URL) | Valid in part | Moved A6 cases (1)–(2) to Constraints with `builtin.rs` URL; moved maturin to completeness + B6; fixed Glean.js wording; linked `magnus` README; kept Inferred sidecar sentence |
| 1, 2 | suspicions | ADR-0010 implementation status; local files/404/links | 1 valid (promoted); rest invalid/no action | Qualified ADR-0010 as "decides to move ...; implementation status Unverified" |
| 2, 1 | S1 | Packaging retry vs fix (`napi-rs` recovery; decision 0006 scope) | Valid | Quoted `napi-rs` recovery in A2; distinguished retry from packaging fix and decision 0006 scope in Fit §1 and Bearing 0006 |
| 2, 1 | S2, S3, R1 | Unstated orphan-rule motive for core-crate placement; blanket wrapper rule | Valid | Removed unstated motive (labelled Inferred); scoped wrapper need to exposed foreign types; cited `transectpy/src/lib.rs` |
| 2, 1 | S4 | Statsig version drift promoted to behavioural drift & primary motive | Valid | Kept "version drift" and headcount-decoupling motive; distinguished duplicated logic vs Unleash's behavioural drift in Bearing |
| 2, 1 | S5, R2, R3 | Dangling `(Section 12)` refs; missing Wasm/runtime threading follow-up | Valid | Replaced all 7 refs with exact heading & item numbers; added Follow-up #7 |
| 2, 1 | S6 | Temporal's stated IPC sidecar rejection omitted | Valid | Quoted Temporal blog in A9 and added stated rejection to Fit §5 |
| 2, 1 | R4 | Fit §1 says "every adopter surveyed" links core directly | Valid in part | Scoped to recorded paths (`A7`/`A8`/`A9`/`A10`), preserving `Unverified` for `C8`/`C9`/`A11` |
| 2, 1 | R5 | Fit asymmetry on Route 1 packaging/panics and Routes 3–4 decision 0006 | Valid in part | Added Route 1 packaging details, explicit raised-exception conflict with `NeverFailsNeverBlocks` in Routes 1–2, and decision 0006 scope notes in Routes 3–4 |
| 2, 1 | R6 | Unlabelled Wasm single-artefact inference in Fit §4 | Valid in part | Labelled Inferred and noted host runtime parity Unverified |
| 2, 1 | R7 | Front matter "names no open question"; Diplomat/`wasm-bindgen` `unsafe` in table | Valid in part | Clarified Front matter open-question context; corrected Diplomat and `wasm-bindgen` `unsafe` cells |
| 2, 1 | suspicions | OpenDAL #9508 wording; missing research 16/19/22 in copy; crates.io 403 | 1 wording fix; rest invalid/no action | Replaced "cited as difficult" in Fit §2 with OpenDAL ASF redesign & Confluent `CGO_ENABLED` |
| 2, 2 | S1 | Bearing 0006 assigns decoupling motive to all six projects | Valid | Separated observed decoupling from OpenDAL and Unleash's two stated reasons |
| 2, 2 | S2 | Fit §6 upgrades Prometheus SHOULD avoid blocking to mandate | Valid | Restored RFC 2119 MUST (thread safe) vs SHOULD (avoid blocking) |
| 2, 2 | R1 | Fit §1 omits crate-boundary/orphan-rule point in bullets | Valid in part | Added foreign-type newtype note to Fit §1 `One behaviour` bullet |
| 2, 2 | R2 | Fit §1 folds Prisma OS/OpenSSL matrix into "JS edge runtimes" | Valid | Separated Prisma's two constraints and noted OpenSSL dimension depends on undecided core links |
| 2, 2 | R3 | Caught-panic asymmetry across Fit Routes 1, 2 and 3 | Valid | Quoted UniFFI `InternalError` exception in B1 & Fit §3; clarified Route 2 adopters report errors rather than suppressing |
| 2, 2 | R4 | Unlabelled Inferred on `napi-rs` retry under decision 0006 | Valid in part | Added explicit **Inferred** labels in Fit §1 and Bearing 0006 |
| 2, 2 | R5 | Bearing 0003 "B6 and A10 record none" implies placement search | Valid in part | Clarified B6 and A10 searches targeted other questions |
| 2, 2 | R6.1–6.5 | Prisma `binary` v6; Follow-up 2 clippy & 3 A3; Statsig 3 authors; line 63 spec range/matches | Valid / valid in part | Fixed all five items |
| 2, 2 | suspicions | `crates.io` 403, `blog.mozilla.org`, pins, relative files, commit hashes | Invalid / no action | Verified all commits in `git log`; no further edits |

### Open points

- **`blog.mozilla.org` HTTP 403 refusal.** `blog.mozilla.org` returned HTTP 403 to the fetch tool. During the survey, `survey-C` attempted two further fetches (different user agent; WordPress API) that the session's permission system refused before they ran; the host was never fetched again. Two quotations in B6 from Travis Long's 2020-10-21 post were read from an Internet Archive copy (`web.archive.org`, snapshot `20260412162524`). Asked on 2026-12-04 whether to keep them, the maintainer chose "Keep, labelled (Recommended)", covering that archived post only. C1 therefore keeps `No stated rationale found` for Glean.js (listing all searched sources and the 403 / Bugzilla REST refusals); whether to check the two 2020 Glean.js posts via Wayback remains the maintainer's choice.
- **Triage and survey model overlap.** Independent triage ran on Claude Opus 5.5 (`claude-opus-5-5`), which differs from both the drafting author (`gemini-4-neon-high`) and all reviewers (`gpt-6-astra`, `gpt-6.2-sol`, `gemini-4-hydrogen-high`), but shares a model with the three initial survey subagents.
- **Final round fixes not re-reviewed.** The wording fixes from KM2 Round 2 (`7e52fe1`) were not reviewed again (two-round maximum per key moment); they passed the machine quote check, phrase check and `just check-docs`.
- **Not examined.** Dedicated local daemon/sidecar comparables (DogStatsD/Datadog Agent, OpenTelemetry Collector, Dapr), optional tools/adopters skipped for budget (`neon`, `magnus` beyond its README `unsafe` note, `cxx`, `Interoptopus`, Automerge, Delta kernel, DuckDB, Bitwarden, Sentry, `upb`, PyIceberg), and the unread items listed under "Leads not examined".
- **Follow-ups for measurement.** Seven questions that only compile probes or benchmarks can settle are listed in the research file; none was measured here.
- **What stays open for the maintainer.** Whether a third host language will be added, which route (or mix of routes) it would take, whether "one behaviour" extends to a third language, and whether decisions 0003, 0004 or 0006 should ever be revisited.

### Gates and files

- **Baseline** (`ai_tmp/client-spec-research/28/baseline-check.log`, at `bf6deef`): the first run (`baseline-check-before-allium.log`, 23:13 local) failed only on `check-specs` and `analyse-specs` ("allium is not installed; this project pins 3.6.1"); `just install-allium` then answered "allium 3.6.1 is already installed" (`.tools/bin/allium` timestamped 23:14:44 local; what installed it is not established); `just sync` was not run. The rerun at `bf6deef` ended:

  > All checks passed and the worktree is unchanged.

- **`just check-docs`** passed after the initial draft and after every round of fixes (`9775e0a`, `c5abb18`, `77754b2`, `7c08527`, `c67563e`, `7e52fe1`).
- **Quotations and phrases.** `check_quotes.py` at `7e52fe1`: `checked=158 exact=158 collapsed_only=0 failed=0 distinct_links=102 without_source_line=0`, with `--negative` reporting `NEGATIVE CONTROL PASSED (both failed as they should)`. `check_phrases.py`: `phrases=162 not_found=14` (13 internal headings of the research file and the `r-polars` issue #1152 title, all verified by hand).
- **Change review (`review-change`)** (low reasoning effort on Codex `gpt-6-astra`, on `main...HEAD` at `9f5d465`): no findings; checked all seven `AGENTS.md` invariants, `docs/project/open-decisions.md`, `_transectpy.pyi`, scope (only the two ticket-28 files changed, no code added) and hand-back consistency.
- **Final `just check`**, at `ebec0f9` (with rustup's `~/.cargo/bin` ahead of `.pixi` on `PATH`; the commit that updates the ticket status, acceptance checkboxes and this note is then re-checked with `just check`):

  > All checks passed and the worktree is unchanged.
- **Changed files:** `git diff main...HEAD --stat` shows only this ticket and `research/28-how-other-languages-reach-a-rust-core.md`. No other tracked file is changed and no code is added. At the maintainer's request the branch was pushed and opened as pull request #26.

### Acceptance

- [x] Each route, what comparable projects chose, what each route costs, what it asks of the core and the thin client that skips the core are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [x] At least one comparable that chose otherwise, a client written again in each language among them, is recorded with its why, and so is each change of route that was found
- [x] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; none is measured here
- [x] The file says what the findings bear on for decisions 0003 and 0006, reopens neither, and recommends no route and no next language
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added
