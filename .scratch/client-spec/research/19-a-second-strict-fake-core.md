# Research: a second, strict fake core

- **Ticket:** `issues/19-investigate-a-second-strict-fake-core.md`. It bears on the fake core of `docs/specs/transect-client.allium` (`EstablishFakeCore`, `RecordedWrite`, `FakeCoreRecordsWrite`, the surface `FakeCoreRecords`), and on the guarantee `NeverFailsNeverBlocks`. It names open questions 23 and 24 and resolves neither.
- **Sources read:** on 2026-12-01 (UTC), from 04:10 to 04:25 for the survey and from 04:42 to 05:06 for the first review's triage, over its two rounds, and from 05:22 for the second review's and the author's last checks, which was 2026-11-30 in the maintainer's local time (UTC−8). The sections below give the UTC date.
- **Web research:** authorised by the maintainer on 2026-11-30 for this ticket, for the agent working it, for its research subagents and for its reviewers. All of it was read-only: nothing was posted, filed or sent.
- **State of this file:** the findings, up to "Leads not examined", passed the first adversarial review in two rounds. The sections after them, from "What \"strict\" could cover, case by case" to the end, were written after it, and the second review covers them. Nothing here chooses an option, edits the specification or answers an open question.

## How the sources were checked

- **Survey.** Three research subagents each surveyed one group: Rust forms (A), Python forms (B), and strict options with the Prometheus comparison (C). Each was given leads from the author's memory to check, and fetched every source itself with `curl` or the GitHub CLI, read-only. Each saved the raw text and recorded every fetch, with its pin and its time in UTC, in a manifest. All of them fetched between 04:10 and 04:25 UTC on 2026-12-01, which was 2026-11-30 in the maintainer's local time. The sources the first review's triage added were fetched again by the author into a manifest of their own.
- **Pins.** Every link is pinned to a version, a tag or a commit, except issue and pull request threads, which have no versions and are cited by comment id where one comment is meant, and PyPI's JSON for `pyo3-runtime`, which lists every release and has no version.
- **Where a quotation was checked.** Source and documentation files were checked against the raw file at their pin. Issue, pull request, review-comment and commit text was checked against the API's `body` field, read with CRLF line endings as LF; pytest pull request 7231's body is the one quotation here that needs that. A versioned web page was checked against its text with the HTML tags stripped, where inline code appears without backticks.
- **Condensing.** The three reports were condensed into sections A, B and C below. Quotations were moved unchanged, each with its `Source:` line before it.
- **Machine check.** Every blockquote that follows a `Source:` line was checked by machine as a substring of the saved text of the source that line cites. There are 261 blockquotes, from 135 distinct links, and every one matched character for character. A second check confirmed that each is found in its own cited source, not merely in some saved file; a negative control, with one word changed and one link changed, failed both as it should.
- **What the machine check does not cover.** A short phrase quoted inside a sentence was checked by a second script, over the whole file, against the saved text and the repository files cited, with whitespace and comment markers collapsed; what it could not pair was checked by hand. The quotations from this repository, in "The question" and "What the specification proposes today", were checked against the worktree at `b77d445`.
- **Speakers.** Each stated why names its speaker and their role. A role comes from the project's own record where one exists, and otherwise from GitHub's association field (`OWNER`, `MEMBER`, `COLLABORATOR`, `CONTRIBUTOR`, `NONE`) as it reads today. A reason given by a user, a reviewer or a third party is labelled as such and is not the authors' stated why.
- **Absence.** Where a section says no reason was found, it says where was looked.
- **Earlier research.** Research 16 surveyed some of the same systems (E9, T2, T5, D2, D3). Nothing here is copied from it: where this file covers the same system, its sources were fetched again at a pin.

## The question

The maintainer raised a second fake on 2026-11-25, in ticket 11 (round 14, statement 9a), while confirming the fake core the specification describes. Their words are quoted in full in the ticket. The parts this file turns on:

> One that is more production-like in that it never raises, never causes trouble for the consumer and only collects statistics and other information that we talked about. But then on the other hand, I think that there should also be another fake that is very strict. Provided improperly formatted data or something that's unexpected, it will raise an error in place. It will return an error in place. This might be weirder or more tricky for the Rust client, given the requirements around return types and errors, and given that we don't want to do a panic or anything like that. But for the Python client, it would be easier.

Two things in that answer are cited in this file as what they are, and as nothing more:

- **The reluctance to panic in Rust** is the maintainer's leaning about a strict fake. It is not a decision about one. The repository's lint policy is a separate, settled fact about product code (see "Repository constraints" below).
- **The comparison with the Prometheus client** ("Kind of similar to Prometheus client, where you can do assertions against statistics or something that are collected") was a claim about the non-strict fake. This file checks it in C5 and C6.

## What the specification proposes today

From `docs/specs/transect-client.allium` at `b77d445`. Line numbers are that commit's. These are facts about the proposal as written; none of them is under test here.

### The fake core

- **What establishes one.** `EstablishFakeCore` (line 507) creates a run whose core is `fake`, with no location. Its comment (lines 501 to 506): "The fake core applies the same declaration, row and tenant rules as the production core, the maximum row size included. It has no location, no data writer, no local databases and no queue bound." It is refused on a confluence a forked child inherited, "until open question 23 is decided".
- **What it keeps.** `RecordedWrite` (line 381) holds, per write, the run, the table, the values, the outcome, the attribution, the tenant and `tenant_dropped`. Its comment (lines 376 to 380): attribution and tenant are those the write resolved to "when it was accepted, and absent otherwise", and `tenant_dropped` "is false for every write not accepted".
- **Where a write is recorded.** Two rules create a `RecordedWrite`:
  - `AcceptRowOnFakeCore` (line 707), for an accepted write. It counts the write as accepted, counts `unattributed` and `tenant_dropped` where they apply, raises `FailureCounted` for a dropped tenant, and records the write with its attribution, tenant and `tenant_dropped`. Nothing is queued, given a position or stored (comment, lines 705 to 706).
  - `FakeCoreRecordsWrite` (line 740), on every `WriteDecided` under a fake run, for every outcome other than accepted. It records the outcome with no attribution, no tenant and `tenant_dropped` false. Its comment (lines 737 to 739): "A fake core records every write made while it is in force, with its outcome. That includes a write discarded because its handle's block had ended or because establish was ending."
- **What a test reads.** The surface `FakeCoreRecords` (line 1420), facing test code, exposes for each recorded write its table's namespace and name, its values, outcome, attribution, tenant and `tenant_dropped`.
- **What else a fake run exposes.** The refusals and the dropped tenant raise `FailureCounted` whatever the core (`RefuseInvalidRow`, line 619; `RefuseOversizeRow`, line 632; `AcceptRowOnFakeCore`, line 707). So under a fake run, as in production, they open a failure episode and write host log records (`OpenFailureEpisode`, `LogOnset` and `LogTotal`, lines 953 to 984), and they are counted in the run's per-table counters, which `RunDiagnostics` exposes (line 1327). The only channels the client reports on itself through are the snapshot and the host's logs (`TwoChannels`, line 1319).

### What can already fail loudly under a fake core

Declaring a table and establishing, including establishing a fake core, fail loudly when refused: "an exception in Python, an error result in Rust, never a panic" (`LoudFailure` on the surface `Declaring`, lines 1115 to 1117, and on `Establishing`, lines 1145 to 1151). A refused establish creates no run. Writing never fails (below).

### The outcomes of a write

`WriteOutcome` (line 137): `accepted`, `rejected_invalid`, `rejected_oversize`, `rejected_queue_full`, `discarded_closing`, `discarded_client_closed`. Its comment (line 136): "A fake core records one of these per write."

A write matches exactly one rule, in this order (comment, lines 579 to 585; statement 19, confirmed in ticket 11):

1. **The handle's block has ended** (`DiscardWriteThroughClosedHandle`, line 587). Counted on the confluence as `discarded_client_closed`. Recorded only "if confluence.has_run" (line 593).
2. **No run is in force** (`DiscardWriteWithoutRun`, line 599). Counted on the confluence as `discarded_not_established`. No `WriteDecided` is raised, so nothing is recorded. Its comment (lines 597 to 598) lists the cases: "never established, a failed establish the host caught, an establish that has ended, or a forked child's copy". `has_run` (line 192) is false once a run has ended, so a write after a fake run has ended is in this case too.
3. **The run is closing** (`DiscardWriteWhileClosing`, line 607). Counted as `discarded_closing`, and recorded under a fake run.
4. **The row does not fit** (`RefuseInvalidRow`, line 619): "A missing required column, an unknown column or a value of the wrong type: the row is refused whole and nothing is converted" (lines 617 to 618). Counted as `rejected_invalid`.
5. **The row is too large** (`RefuseOversizeRow`, line 632). Counted as `rejected_oversize`.
6. **The queue is full** (`RefuseRowWhenQueueFull`, line 649). It requires `run.core = production`; its comment (lines 646 to 648): "A fake core has no queue bound, so this never happens there."
7. **Accepted** (`AcceptRow`, line 672, in production; `AcceptRowOnFakeCore`, line 707, under a fake).

Two things an accepted write may carry, which are flags on the outcome `accepted` and not outcomes of their own:

- **Unattributed.** A tenant-scoped row with no tenant "is kept, marked unattributed and counted; it is never attributed to any tenant" (lines 666 to 668). Counted in `unattributed`. It raises no `FailureCounted`, so it is not logged.
- **A dropped tenant.** "A write that names a tenant for a tenant-free table is accepted like any other write to it: the row stores no tenant, and the write is also counted as tenant_dropped and logged" (lines 583 to 585). It raises `FailureCounted(kind: tenant_dropped)`.

Two writes the outcomes do not cover:

- **A snapshot state table cannot be written.** `row_tables` excludes it (line 190), and "this module gives a snapshot state table no way to be written" (line 124). How it is captured is open questions 4 and 5.
- **A table declared against a different confluence from the handle's.** Open question 24 (line 1460) asks what happens to such a write: "Until decided, this module gives it no outcome." `EveryWriteIsCountedOnce` (line 1198) names it as the exception to counting.

### The promises a strict fake would sit beside

- **`NeverFailsNeverBlocks`** (surface `Writing`, line 1193): "Opening a handle, closing one and writing never fail and never block, whatever the state of the confluence, the run, the queue or the data writer. A write returns nothing." As written, its scope has no exception for a fake run.
- **The writing rules' comment** (lines 579 to 585): "None fails, none blocks and none returns anything to the caller."
- **`EveryWriteIsCountedOnce`** (line 1198): a write not accepted is counted once, in the counter its outcome names.
- **`SharedHandle`** (line 1212): until open question 27 is decided, a handle may be used from several threads or tasks at once.
- **The `Writing` guidance** (lines 1216 to 1222): "A handle is a block: a `with` statement in Python, a guard or a closure scope in Rust. A typed row in Rust can rule out most misfits at compile time; the refusal still exists for the rest."
- **The `Establishing` guidance** (lines 1175 to 1178): "establish is a block: a `with` statement in Python, a guard or a closure scope in Rust."

### A reading of the rules, not a statement in them

A fake run has no data writer, so `writer_has_stopped` holds at once (line 272), and a fake run that begins closing is `ready_to_end` as soon as it has nothing waiting (line 273), which under a fake is always. So `FinishClosing` (line 936) can end it in the step after `BeginClosing` (line 906). Under a fake, a write recorded as `discarded_closing` would then be one that arrives between those two steps, which suggests a write from another thread or task while the host ends establish. This is the author's reading of the rules; the specification does not say it.

### What ticket 11 confirmed about the fake core

The maintainer confirmed these for the fake core "that we would provide to the user of the client" (ticket 11, round 3, the aside and the scope question). Each is given here by number and gist; the ticket records the words put and the answers.

- **9a.** A fake core applies the same declaration, row and tenant rules as the production core. Its stated opposite: "a test under a fake core could accept a declaration or a write that production would refuse, or refuse one production would accept." Confirmed on 2026-11-24, and confirmed again in round 14 ("option 1"), in the answer that raised the strict fake.
- **9b.** The maximum row size applies under a fake core.
- **10a.** A fake core has no queue bound, so a write is never refused as queue-full. Confirmed after the agent answered that a queue-full refusal is not seen by the user of the client, only by the host.
- **10b.** A fake core has no location, no data writer and no local databases.
- **12.** A confluence a forked child creates for itself may be given a fake core.
- **16a to 16c.** Under a fake core an accepted row is counted and recorded, given no position, and neither queued nor stored.
- **17.** The record includes writes discarded while the fake core was in force, each with its outcome.
- **18a and 18b.** Each recorded write says whether it dropped a tenant, and the flag is false for every write not accepted.
- **Round 15.** The strict fake is carried by this ticket, chosen over a new open question; "Nothing about it is decided by this answer." In the same round the maintainer answered ticket 16's question about a host that never establishes: "Turned off". The ticket records that no rule changed because of it.

### Repository constraints

Facts about product code, not about a fake:

- **Decision 0004** (`docs/decisions/0004-lint-policy.md`, lines 16 to 17): "A library embedded in a host application should fail through explicit errors, not panics, and a Rust panic becomes an exception at the PyO3 boundary." Outside test code the gate rejects "`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!` and `unimplemented!`" and the assertion macros (lines 30 to 37). A fake core the client gives its users would ship in the library, which this file reads as product code under that rule, not test code; the decision does not say.
- **`AGENTS.md`**, for Rust changes: "Behaviour belongs in the core; the Rust client and the binding translate it."

## The forms at a glance

How each form reports, and whether its authors stated a reason for the form. "In place" means the failure reaches the caller at the call that went wrong; "after the fact" means a later check, by the test or at the end of a scope, finds it. "Stated why" says only whether a reason exists in the authors' words; it says nothing about fit, which the analysis after the survey weighs.

| Form | Comparables | Where it reports | Stated why for the form |
| --- | --- | --- | --- |
| A call that returns its error beside a twin that does not | A1 `cadence` `send` and `try_send`; A2 `Vec::try_reserve`; C6 `WithLabelValues` and `GetMetricWithLabelValues` | The fallible call, in place, by its return value. The twin returns nothing and reports to a handler (A1), returns nothing and aborts on allocation failure (A2), or returns the metric alone and panics (C6) | A1, from a contributor's suggestion the owner relayed and accepted; A2, the RFC; C6, chained calls |
| A panic on a mismatch, in a test double | A3 `tracing-mock`; A4 `mockall` | In place, by a panic inside the call; unmet expectations after the fact, by an explicit call (A3, A4) or at drop (A4) | None found for panicking |
| An exception from a strict test double | B5 autospec and `spec_set`; C4 Mockito `STRICT_STUBS` | In place, at the call; C4 also at the end of the session | B5, the documentation; C4, issue 769 and the javadoc |
| A quiet report turned into an exception | B1 the `"error"` filter; B4 pytest's capture handler | In place, at the call that warned or logged | B1, PEP 230; B4, pull request 7231 |
| A switch at build time | A5 `debug_assert!` and `cfg(debug_assertions)`; A6 Cargo features | Per build, not per call or per test | A5, the std documentation; A6, none recorded for the form: the Cargo book's reason that features be additive is a constraint on it |
| A configurable error handler | C1 the OpenTelemetry specification; C2 OpenTelemetry Rust (removed); C3 OpenTelemetry Python; A1 `cadence`'s handler | Wherever the handler runs; none documented as throwing into the caller | C1, for staging; none for throwing |
| Assertions after the fact over what was collected | C5 `get_sample_value`; C6 `testutil` | After the fact, in the test | C5, a purpose ("intended only for use in unittests"); C6, the package documentation, which prefers mocks that check the expected calls, without saying when they fail |
| An exception on another thread, reported later | B6 pytest's thread and unraisable plugins | After the test phase, as a warning; a failure only under `-W error` | B6, pull request 8055 for reporting; none for warning rather than failing |
| What the end of a scope can report | A7 `Drop`; A8 `std::thread::scope` | `Drop` returns nothing; a closure scope can return a value, and propagates a panic | A7, the API Guidelines; A8, RFC 3151 |
| How a test fails, and what a panic becomes in Python | A9 a `#[test]` returning `Result`; C7 the Rust Book; A10 PyO3's `PanicException` | A Rust test fails on a panic or a returned `Err`; a panic crossing PyO3 becomes a `BaseException` | A9, RFC 1937 (to allow `?`); C7, the Book; A10, pull request 797 and later maintainers |

## A. Rust forms

How Rust libraries let a caller or a test learn of a failure, in place or after the fact, when a call may not panic or returns nothing. Issue and pull request threads were fetched through the GitHub API and are unversioned.

| Form | Sections |
| --- | --- |
| A fallible method beside one that returns nothing | A1 `cadence`, A2 `Vec::try_reserve` and RFC 2116 |
| A panic on a mismatch, or at drop, in a test double | A3 `tracing-mock`, A4 `mockall` |
| Strict behaviour switched on at compile time | A5 `debug_assert!` and `cfg`, A6 Cargo features |
| What the end of a scope can report | A7 `Drop`, A8 `std::thread::scope` |
| A test that fails without the code under test panicking | A9 a `#[test]` returning `Result`, RFC 1937 |
| A Rust panic crossing into Python | A10 PyO3's `PanicException` |

### A1. cadence (1.8.0)

A StatsD metrics client for Rust. Tag `1.8.0`, crates.io's latest version; the crate record's `updated_at` is 2026-04-11. Read 2026-12-01.

**What it does**

`count`, the plain counter call, returns a `Result`:

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/client.rs
>     fn count(&self, key: &str, count: T) -> MetricResult<Counter> {

The tag builder has two terminal methods. `try_send` returns the `Result` and `send` returns nothing:

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/builder.rs
>     pub fn try_send(self) -> MetricResult<T> {

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/builder.rs
>     pub fn send(self) {

`send` passes an error to a handler set on the client. The default handler discards it:

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/builder.rs
>     /// By default, if no handler is given, a "no-op" handler is used that
>     /// simply discards all errors.

The handler is a plain function value. It receives invalid input as well as I/O failures, and is told not to panic:

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/client.rs
>         F: Fn(MetricError) + Sync + Send + RefUnwindSafe + 'static,

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/client.rs
>     /// correctly. Either due to invalid input, I/O errors encountered when trying

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/client.rs
>     /// The error handler should consume the error without panicking. The error

**The stated why**

The crate documentation. The repository owner is `56quarters`; the lines were not blamed.

Source: https://github.com/56quarters/cadence/blob/1.8.0/cadence/src/lib.rs
> //! When sending metrics sometimes you don't really care about the `Result` of
> //! trying to send it or maybe you just don't want to deal with it inline with
> //! the rest of your code.

The split came from issue #65 (unversioned), which the owner (`56quarters`, `OWNER`) opened on 2018-03-15. A warning on an unused builder (from #63) also fired on a builder that was correctly sent:

Source: https://github.com/56quarters/cadence/issues/65
> To avoid the warning, users need to do *something* with the `Result` from `.send()`, like...

The owner relayed a contributor's (`robinst`, `CONTRIBUTOR`) suggestion as the remedy:

Source: https://github.com/56quarters/cadence/issues/65
> adding another method to `MetricBuilder` that sends the metric but does not return a result so that callers aren't forced to do something perfunctory with it.

The owner then accepted an error handler and a change to `send` itself:

Source: https://github.com/56quarters/cadence/issues/65#issuecomment-376358475
> I like the idea of some sort of error handler such that errors aren't completely ignored.

Source: https://github.com/56quarters/cadence/issues/65#issuecomment-376358475
> Actually, I guess the breaking change might be fine since it's limited to the `MetricBuilder`.

The changelog records what shipped:

Source: https://github.com/56quarters/cadence/blob/1.8.0/CHANGES.md
> * **Breaking change** - Rename the `MetricBuilder::send()` method to
>   `MetricBuilder::try_send()` and create a new `.send()` method that discards

The handler-plus-two-methods shape was proposed by contributors, so it is their reason, not a stated why. `pjenvey` (`CONTRIBUTOR`) proposed it, and `robinst` (`CONTRIBUTOR`) named the pair:

Source: https://github.com/56quarters/cadence/issues/65#issuecomment-376331042
> Maybe StatsdClient could have an error_handler (say defaulting to logging an error!) while changing send to not return a Result, w/ an alternative send API that does.

Source: https://github.com/56quarters/cadence/issues/65#issuecomment-376357121
> So you'd probably have `send() -> ()` and `try_send() -> Result` methods?

**Inferred**

On the builder, the method that returns nothing is the addition and the fallible form came first. `count`, the plain call checked, still returns a `Result`. The other plain calls were not checked.

**No stated rationale found**

- Why the default handler discards rather than logs, which `pjenvey` had proposed. Looked in #65's comments, `CHANGES.md` (entry v0.14.0) and `lib.rs` at the tag.
- Why the pair was named `send`/`try_send`. The names came from a contributor's question, and the owner gave no reason.

**Constraints**

- A metrics client on the host's serving path.
- The handler is set once per client, so every `send` through that client reports the same way.
- History: v0.13.2 (2018-03-13) added the unused-builder warning, and v0.14.0 (2018-04-11) split `send`/`try_send`.

**Costs and dissent**

- The change broke callers: `send` kept its name and changed its return type.
- A failure through `send` reaches only the handler, not the call site.
- Under the default handler, invalid input through `send` is discarded silently.
- A contributor (`pjenvey`, `CONTRIBUTOR`) questioned whether callers use the `Result` at all:

Source: https://github.com/56quarters/cadence/issues/65#issuecomment-376331042
> do most users ignore send results?

**Unverified**

- Who wrote the `lib.rs` paragraph.
- Whether the other plain metric calls besides `count` return `Result`.

### A2. `Vec::try_reserve` and RFC 2116, "fallible collection allocation" (Rust 1.100.1; rust-lang/rfcs at `058b4d0`)

A std method that returns a `Result` beside an infallible `reserve` that returns `()`. Read 2026-12-01.

**What it does**

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/alloc/src/vec/mod.rs
>     #[stable(feature = "try_reserve", since = "1.57.0")]

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/alloc/src/vec/mod.rs
>     /// If the capacity overflows, or the allocator reports a failure, then an error
>     /// is returned.

**The stated why**

RFC 2116's own text. The pull request was opened by `Gankra` (`CONTRIBUTOR` on rust-lang/rfcs) and merged on 2018-02-07; passages are attributed to the RFC text only. A separate method is added beside the existing one:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> * For users without unwinding, a `try_reserve() -> Result<(), CollectionAllocErr>` method is added.

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> These would have the exact same APIs as their infallible counterparts, except that OOM would be exposed as an error case, rather than a call to `Alloc::oom()`.

Why the infallible form stays the default:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> Early on in Rust's history we made a policy decision not to expose this fact at the API level, preferring to abort. This is because most developers aren't prepared to handle it, or interested.

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> The second is that the author still considers it legitimately correct to discourage handling OOM by default, for the reasons stated in earlier sections.

The same reason, given for the RFC's other half, an `oom=panic` flag. This passage is about the flag, not `try_reserve`:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> We expose a flag, rather than changing the default, because we maintain that *by default* Rust programmers should not be trying to recover from allocation failures.

On a fallible method versus a fallible type, the RFC records both and decides neither, leaving them as future work:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> Broadly speaking, there's two schools of thought here: fallible operations should just be methods, and fallible operations should be distinguished at the type-level.

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> Fairly straight-forward, but a bunch of duplicate code.

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> All of the type-based solutions also suffer from a fairly serious problem: they can't implement many core traits in the fallible state.

**Inferred**

None.

**No stated rationale found**

For the `try_` prefix itself, which the RFC uses without a reason. Looked in the RFC text at the pin. The tracking issue rust-lang/rust#48043 was not read.

**Constraints**

- The RFC sets out four user profiles (embedded, Gecko, server, runtime) that disagree on whether allocation failure should be handled.
- The infallible path stays the default for all of them; the fallible method is an opt-in at each call site.

**Costs and dissent**

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> `try_reserve`'s only serious drawback is that it isn't a complete solution, and it may not idiomatically match future "complete" solutions to the problem.

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/2116-alloc-me-maybe.md
> It should be noted that this appears to be a source of massive disagreement. Even within the gecko codebase, there are supporters of both approaches, and so it actually supports both. This is probably not a situation we should strive to emulate.

**Unverified**

- Whether `oom=panic` shipped as described.
- Which passages Gankra wrote.

### A3. tracing-mock (0.1.0-beta.3)

The tracing project's mock `Subscriber` for tests. Tag `tracing-mock-0.1.0-beta.3`; crates.io has betas only. Read 2026-12-01.

**What it does**

It checks an ordered queue of expectations as each callback arrives:

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/subscriber.rs
> //! `MockSubscriber` has expectations set on it which are later
> //! validated as the code under test is run.

A mismatch panics in place, inside the callback, and so inside the instrumented call:

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/subscriber.rs
>             Some(ex) => ex.bad(&self.name, format_args!("observed event {:#?}", event)),

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/expect.rs
>             Expect::Event(e) => panic!(

When the queue is empty, the `event` callback's match arm for no expectation does nothing:

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/subscriber.rs
>             None => {}

A further event is therefore accepted unless the test calls `.only()`, which queues a terminal `Expect::Nothing`:

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/subscriber.rs
>     pub fn only(mut self) -> Self {
>         self.expected.push_back(Expect::Nothing);

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/expect.rs
>             Expect::Nothing => panic!(

An unmet expectation is reported only by an explicit call on a separate handle, which panics:

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/subscriber.rs
> //! // Use the handle to check the assertions. This line will panic if an
> //! // assertion is not met.
> //! handle.assert_finished();

Neither `subscriber.rs` nor `expect.rs` at the tag has a `Drop` implementation. `run()` drops the handle:

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/src/subscriber.rs
>     /// return a [`MockHandle`]. This is useful if the desired
>     /// assertions can be checked externally to the subscriber.

**The stated why**

Why it was published (issue 539, unversioned). It was filed by `yaahc` (`COLLABORATOR`):

Source: https://github.com/tokio-rs/tracing/issues/539
> Publish the contents of `tracing/tracing/tests/support` and any other necessary machinery so that they can be added as a dev dependency

The maintainer's (`hawkw`, `MEMBER`) conditions for publishing included this:

Source: https://github.com/tokio-rs/tracing/issues/539#issuecomment-574411576
> - [x] ensure there are no double panics/panics in drop

**Inferred**

None.

**No stated rationale found**

For why a mismatch panics in place rather than being recorded for later, and for why there is no drop-time check. Looked in:

- issue 539 and its comments;
- the README, the `subscriber.rs` and `expect.rs` docs, and the CHANGELOG at the tag;
- the search `repo:tokio-rs/tracing tracing-mock panic`: 7 results, of which only 539 was opened;
- the search `repo:tokio-rs/tracing mock "double panic"`: 539 only.

**Constraints**

- A dev-dependency in beta. Issue 539 was opened 2020-01-14; the first crates.io beta was announced in it on 2024-11-29 (comment 2508209025, `hds`, `CONTRIBUTOR`).
- The README asks for an exact pin:

Source: https://github.com/tokio-rs/tracing/blob/tracing-mock-0.1.0-beta.3/tracing-mock/README.md
> While `tracing-mock` is in beta, it is recommended that an exact version is

**Costs and dissent**

A contributor's pre-publication checklist (`hds`, `CONTRIBUTOR`):

Source: https://github.com/tokio-rs/tracing/issues/539#issuecomment-1314466244
> - [x] Add negative tests for all assertions (as in, we should test that `tracing-mock` will correctly fail a test if the code under test is wrong) - this should also test that there are no double panics

A user (`mladedav`, `CONTRIBUTOR`):

Source: https://github.com/tokio-rs/tracing/issues/539#issuecomment-2067762672
> the double panics happened to me a few times

**Unverified**

Whether other modules (for example `layer.rs`) have a `Drop` check; only `subscriber.rs` and `expect.rs` were read.

### A4. mockall (0.15.0)

A mock-object generator for Rust traits and structs. Tag `v0.15.0`, crates.io's `max_stable_version`. Read 2026-12-01.

**What it does**

An unexpected call panics in place:

Source: https://github.com/asomers/mockall/blob/v0.15.0/mockall/src/lib.rs
> //!   the preprogrammed return values supplied in the previous step.  Any
> //!   accesses contrary to your expectations will cause a panic.

Source: https://github.com/asomers/mockall/blob/v0.15.0/mockall/src/lib.rs
> //! matching expectation is used.  Only if none of the expectations match does
> //! Mockall panic.

Source: https://github.com/asomers/mockall/blob/v0.15.0/mockall_derive/src/mock_function.rs
>             concat!(#desc_fmt, ": No matching expectation found"), #desc_args);

Two separate mechanisms check call counts after the fact.

1. **At drop.** The generated `Drop` checks each expectation's count, and skips the check while the thread is already panicking:

Source: https://github.com/asomers/mockall/blob/v0.15.0/mockall_derive/src/mock_function.rs
>             impl #ig Drop for Common #tg #wc {
>                 fn drop(&mut self) {
>                     if !::std::thread::panicking() {

Source: https://github.com/asomers/mockall/blob/v0.15.0/mockall_derive/src/mock_function.rs
>                                 panic!("{}: Expectation({}) called {} time(s) which is fewer than expected {}",

2. **`checkpoint`.** An explicit method that validates and then clears all expectations:

Source: https://github.com/asomers/mockall/blob/v0.15.0/mockall/src/lib.rs
> //! `checkpoint` method.  When called, it will immediately validate all methods'
> //! expectations.  So any expectations that haven't satisfied their call count
> //! will panic.

**The stated why**

The owner (`asomers`, `OWNER`) on why `checkpoint` clears rather than only checks (issue 598, unversioned):

Source: https://github.com/asomers/mockall/issues/598#issuecomment-2274348002
> FTR, the reason that the `checkpoint` method clears existing expectations, rather than just checks that they are satisfied, is due to the precedent set by the Mockers crate.

The owner on what a drop-time check cannot do (issue 461). This is a constraint the owner stated, not a design why:

Source: https://github.com/asomers/mockall/issues/461#issuecomment-1523857429
> There isn't anything that Mockall can do to ensure that your expectations got satisfied after the test's main thread returns, because at that point the test's status is fixed and there's no way to change it.

Source: https://github.com/asomers/mockall/issues/461#issuecomment-1444047588
> Also, you can use `mockedObject.checkpoint()` to verify that all of its expectations have been satisfied prior to dropping the object.

**Inferred**

A mocked method keeps its declared return type, so mockall cannot add an error to it. For a return type with no room for one (`u32`, say), a panic is the one way left to report an unexpected call at the call itself. Reporting after the fact is another channel, and mockall uses it for call counts (at drop, or at `checkpoint`). A user can also add a last expectation with a fallback value, which then matches the call instead of reporting it:

Source: https://github.com/asomers/mockall/blob/v0.15.0/mockall/src/lib.rs
> //! specificity.  The last expectation can provide a default or fallback value,

Which channels mockall's authors considered is not stated. This is inferred from the API shape.

**No stated rationale found**

For why a mismatch panics rather than returns an error, and for why counts are checked at drop. Looked in:

- `lib.rs` and the CHANGELOG at the tag;
- issues 461, 472, 491, 671, 366 and 598;
- the searches `repo:asomers/mockall panic drop` (16 results), `"double panic"` (4), `return error instead of panic` (10) and `checkpoint` (27). Titles were read, and only the listed issues were opened.

**Constraints**

The drop-time check runs on whichever thread drops the mock. From issue 461 (`vikz95`, `CONTRIBUTOR`):

Source: https://github.com/asomers/mockall/issues/461
> But if the mocked object is passed to another task the panic happens in a separate thread, it is not propagated to the main thread and the test succeeds.

**Costs and dissent**

Users report verification at drop as a limitation. Issue 598 (`NONE`):

Source: https://github.com/asomers/mockall/issues/598
> I'm having an issue with the fact that mock assertions are exclusively verified on drop.

Issue 671 (`joprice`, `NONE`). The user reports that a test returning `Err` failed with the mock's count message instead:

Source: https://github.com/asomers/mockall/issues/671#issuecomment-3675514114
> Is there a way to configure the mock not to use drop, and manually verify at the end, so that it only verifies if the code reached the end of the test successfully?

The owner's one-line reply:

Source: https://github.com/asomers/mockall/issues/671#issuecomment-3675558895
> that's because your test function drops the Mock _before_ it panics.

Panicking at drop has caused double panics. The owner in issue 491:

Source: https://github.com/asomers/mockall/issues/491#issuecomment-1717896494
> Static methods that are called too many times (but not too few), will trigger this double panic.

Source: https://github.com/asomers/mockall/blob/v0.15.0/CHANGELOG.md
> - Fix a panic during Drop for static methods.  One way to trigger it is by
>   calling the method more times than is allowed by a `.times()` constraint.

The owner's advice against asserting inside a matcher:

Source: https://github.com/asomers/mockall/issues/366#issuecomment-1676104031
> Don't assert within the `withf` function.  Instead, just check those values and return false if they don't match.

A user's request (`NONE`, issue 366, open) for a captured record to assert on afterwards:

Source: https://github.com/asomers/mockall/issues/366
> When mocking a method that takes complex structures as parameters, it is common to prime the mock to capture that argument, and subsequently assert on it.

**Unverified**

The mechanism behind issue 671. It rests on a user's report and the owner's one-line reply, and was not reproduced.

### A5. `debug_assert!`, `cfg(debug_assertions)` and `cfg(test)` (Rust 1.100.1; Reference at `e24eecf`)

Checks compiled in or out by build configuration. The Reference commit `e24eecf` is the `src/doc/reference` submodule of rust-lang/rust at tag 1.100.1. Read 2026-12-01.

**What it does**

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/macros/mod.rs
> /// Unlike [`assert!`], `debug_assert!` statements are only enabled in non
> /// optimized builds by default. An optimized build will not execute
> /// `debug_assert!` statements unless `-C debug-assertions` is passed to the
> /// compiler.

`cfg(debug_assertions)`:

Source: https://github.com/rust-lang/reference/blob/e24eecf97b0c9a6dbac67191098204dc8a190aaa/src/conditional-compilation.md
> Enabled by default when compiling without optimizations. This can be used to enable extra debugging code in development but not in production.

`cfg(test)`:

Source: https://github.com/rust-lang/reference/blob/e24eecf97b0c9a6dbac67191098204dc8a190aaa/src/conditional-compilation.md
> Enabled when compiling the test harness.

**The stated why**

The std documentation (the Rust project; passage not blamed):

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/macros/mod.rs
> /// compiler. This makes `debug_assert!` useful for checks that are too
> /// expensive to be present in a release build but may be helpful during
> /// development.

**Inferred**

`cfg(test)` is set by `rustc --test` on the crate being tested. A library's own `#[cfg(test)]` code would therefore not be compiled when a downstream crate runs its tests. No source read here confirms this.

**No stated rationale found**

For `cfg(test)`: the Reference states what it does, not why. Not applicable for `debug_assert!`.

**Constraints**

`debug_assert!` panics when it fires. It is switched per build profile (or by `-C debug-assertions`), not per call or per test.

**Costs and dissent**

The same doc on the switched-off state:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/macros/mod.rs
> /// An unchecked assertion allows a program in an inconsistent state to keep
> /// running, which might have unexpected consequences but does not introduce
> /// unsafety as long as this only happens in safe code.

**Unverified**

The downstream `cfg(test)` behaviour described under "Inferred".

### A6. Cargo features should be additive (Cargo 0.101.0, shipped with Rust 1.100.1)

The Cargo book's rule for feature flags. Tag `0.101.0` is identical (GitHub compare status `identical`) to the `src/tools/cargo` submodule of rust-lang/rust at 1.100.1. Read 2026-12-01.

**What it does**

Cargo builds a dependency once, with the union of features that its dependents enable:

Source: https://github.com/rust-lang/cargo/blob/0.101.0/doc/book/src/reference/features.md
> When a dependency is used by multiple packages, Cargo will use the union of
> all features enabled on that dependency when building it.

Under resolver 2, dev-dependencies activate features only for targets that need them:

Source: https://github.com/rust-lang/cargo/blob/0.101.0/doc/book/src/reference/features.md
> * [Dev-dependencies] do not activate features unless building a [Cargo target][target] that
>   needs them (like tests or examples).

**The stated why**

The Cargo book (the Cargo team's documentation; passage not blamed):

Source: https://github.com/rust-lang/cargo/blob/0.101.0/doc/book/src/reference/features.md
> A consequence of this is that features should be *additive*. That is, enabling
> a feature should not disable functionality, and it should usually be safe to
> enable any combination of features.

Its advice for behaviour that must differ:

Source: https://github.com/rust-lang/cargo/blob/0.101.0/doc/book/src/reference/features.md
> * Architect the code to allow the features to be enabled concurrently, and use
>   runtime options to control which is used.

**Inferred**

Under unification, a feature that changes behaviour (say, from silent to failing) is on for every dependent once any dependent enables it.

**No stated rationale found**

Not applicable.

**Constraints**

Features are unified per build. Under resolver 2, a dev-dependency's features stay out of a normal build unless a target needs them.

**Costs and dissent**

The book allows exceptions:

Source: https://github.com/rust-lang/cargo/blob/0.101.0/doc/book/src/reference/features.md
> There are rare cases where features may be mutually incompatible with one
> another. This should be avoided if at all possible,

A library that declined a feature changing runtime behaviour: PyO3 PR 3057, with its maintainers' reasons quoted in A10.

**Unverified**

Who wrote the "additive" passage.

### A7. What `Drop` can report at the end of a scope (Rust 1.100.1; API Guidelines at `97a0969`)

A destructor's signature and panic rules. Read 2026-12-01.

**What it does**

`drop` takes `&mut self` and returns nothing:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/ops/drop.rs
>     fn drop(&mut self) {

A panic in `drop` during unwinding is a double panic. The same passage names a reporting use for checking `panicking()` first:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/ops/drop.rs
>     /// Implementations should generally avoid [`panic!`]ing, because `drop()` may itself be called
>     /// during unwinding due to a panic, and if the `drop()` panics in that situation (a “double
>     /// panic”), this will likely abort the program. It is possible to check [`panicking()`] first,
>     /// which may be desirable for a `Drop` implementation that is reporting a bug of the kind
>     /// “you didn't finish using this before it was dropped”;

Destructors do not run on some exits:

Source: https://github.com/rust-lang/reference/blob/e24eecf97b0c9a6dbac67191098204dc8a190aaa/src/destructors.md
> There are some ways to terminate the process without [unwinding], in which case destructors will not be run.

**The stated why**

The Rust API Guidelines (rust-lang/api-guidelines, default branch at `97a0969`; passage not blamed):

Source: https://github.com/rust-lang/api-guidelines/blob/97a0969cb07fe4cabb0eed8a56234053f47d83dc/src/dependability.md
> Destructors are executed while panicking, and in that context a failing
> destructor causes the program to abort.

Source: https://github.com/rust-lang/api-guidelines/blob/97a0969cb07fe4cabb0eed8a56234053f47d83dc/src/dependability.md
> Instead of failing in a destructor, provide a separate method for checking for
> clean teardown, e.g. a `close` method, that returns a `Result` to signal
> problems.

**Inferred**

`drop` returns nothing to the caller, so a destructor can report only as a side effect:

- by panicking;
- by calling a handler or logging, as A1's handler does for `send`;
- by writing state that something else reads later.

A `Result` must come from a separate explicit method, which the caller has to remember to call. mockall (A4) uses a panic in `Drop` plus `checkpoint`; tracing-mock (A3) uses only an explicit call.

**No stated rationale found**

For why `Drop::drop` returns `()` rather than a `Result`. Looked in `core/src/ops/drop.rs` at the tag and the Reference's `destructors.md`; no RFC was searched.

**Constraints**

- Unwinding runs destructors; `panic = "abort"` and `process::exit` do not.
- At 1.100.1 `Drop` is declared `pub const trait Drop`, with a default `drop` that calls `pin_drop`. This is unstable machinery and does not change the signature.

**Costs and dissent**

The two sources differ in strength. The API Guidelines say a failing destructor aborts the program; std says only that it will likely abort. Both are quoted above.

**Unverified**

The exact conditions under which a double panic aborts at 1.100.1; the panic runtime was not read.

### A8. `std::thread::scope` and RFC 3151 (Rust 1.100.1; rust-lang/rfcs at `058b4d0`)

A closure scope that joins its threads before it returns. Read 2026-12-01.

**What it does**

The scope returns whatever the closure returns:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
> pub fn scope<'env, F, T>(f: F) -> T

If an unjoined child thread panicked, the scope itself panics with a fresh message:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
> /// If any of the automatically joined threads panicked, this function will panic.

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
>             panic!("a scoped thread panicked")

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
> /// If you want to handle panics from spawned threads,
> /// [`join`][ScopedJoinHandle::join] them before the end of the scope.

**The stated why**

RFC 3151's text. The pull request was opened by `bstrie` (`CONTRIBUTOR`) and merged on 2022-01-22. A closure, not a guard:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
> Fortunately, the old scoped threads could be fixed by relying on closures rather than
> guards to ensure spawned threads get automatically joined.

A panic rather than a returned list of panics:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
> * Return a `Result` from `scope` with all the captured panics.

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
>   * This quickly gets complicated, as multiple threads might have panicked.

Under prior art, of the "two designs Crossbeam's scoped threads went through", its old one (0.2.12) and its new one (0.7.1), the first difference the RFC lists:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
> 1. `scope()` now propagates unhandled panics from child threads.
>     In the old design, panics were silently ignored.

A test-related motivation:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
>     This is sometimes a problem in unit tests, where "dangling" threads can accumulate
>     if unit tests spawn threads and forget to join them.

**Inferred**

A closure scope can hand back a value, including a `Result`, when it ends; a `Drop` guard (A7) cannot.

**No stated rationale found**

Not applicable.

**Constraints**

- The scope blocks until all its threads finish, and reports by return value or by panic.
- `thread::scoped`, a guard-based design from before 1.0, was removed for unsoundness. The RFC links this as the leakpocalypse.

**Costs and dissent**

- The RFC rejected its own alternative of a `Result` of panics as complicated (quoted above).
- Research 16, section D2, lists further dissent (the RFC 1084 thread and the scoped-task trilemma). It was not re-fetched here.

**Unverified**

Who wrote the RFC 3151 text. Its Start Date is 2019-02-26, so the text may predate `bstrie`'s pull request.

### A9. A `#[test]` that returns `Result` (Reference at `e24eecf`; RFC 1937 at rust-lang/rfcs `058b4d0`)

How a Rust test fails without a panic. Read 2026-12-01.

**What it does**

Source: https://github.com/rust-lang/reference/blob/e24eecf97b0c9a6dbac67191098204dc8a190aaa/src/attributes/testing.md
> The `test` attribute may only be applied to [free functions] that are monomorphic, that take no arguments, and where the return type implements the [`Termination`] trait.

Source: https://github.com/rust-lang/reference/blob/e24eecf97b0c9a6dbac67191098204dc8a190aaa/src/attributes/testing.md
> * Tests that return a `Result<(), E>` pass as long as they return `Ok(())`.

**The stated why**

RFC 1937's text ("`?` in `main`"). The pull request was opened by `zackw` (`CONTRIBUTOR`) and merged on 2017-07-17. Its aim is to let `?` be used:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/1937-ques-in-main.md
> Allow the `?` operator to be used in `main`, and in `#[test]`
> functions and doctests.

For `#[test]`, the RFC calls the old state minor:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/1937-ques-in-main.md
> This is only an inconvenience for `#[test]`
> functions, same as for `main`, but it's a major problem for doctests,

Its principle on panics, stated in a design goal about `main`, not tests:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/1937-ques-in-main.md
> 1. Errors returned from `main` in a hosted environment should
>    *not* trigger a panic, consistent with the general language
>    principle that panics are only for bugs.

**Inferred**

A test written with `?` fails on the first `Err` from the code under test, and nothing in that code panics. This needs the code under test to return a `Result`: a call that returns `()` gives `?` nothing to act on.

**No stated rationale found**

For tests specifically, beyond the passages quoted. The motivation centres on `main` and doctests.

**Constraints**

The harness classifies a test by the return value's `report` (`Termination`). Libtest's internals at 1.100.1 were not read.

**Costs and dissent**

The RFC's own drawback:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/1937-ques-in-main.md
> Generalizing the return type of `main` complicates libstd and/or the
> compiler.

An interaction reported in mockall issue 671 (A4): by a user's report and the owner's one-line reply, a mock checked at drop panicked before an `Err` from the test reached the harness.

**Unverified**

- Libtest's internal handling of `Err`.
- The A4 interaction (not reproduced).

### A10. PyO3 `PanicException` (0.30.1)

The Rust–Python binding. A Rust panic in a function called from Python becomes a Python exception. Tag `v0.30.1`. Read 2026-12-01.

**What it does**

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/panic.rs
> The exception raised when Rust code called from Python panics.
>
> Like SystemExit, this exception is derived from BaseException so that
> it will typically propagate all the way through the stack and cause the
> Python interpreter to exit.

Introduced in 0.10.0:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/CHANGELOG.md
> - Panics will now be raised as a Python `PanicException`. [#797](https://github.com/PyO3/pyo3/pull/797)

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/CHANGELOG.md
> ## [0.10.0] - 2020-05-13

**The stated why**

PR 797 (unversioned), opened by `davidhewitt` (`MEMBER`) and merged 2020-05-05. On raising rather than aborting:

Source: https://github.com/PyO3/pyo3/pull/797#issuecomment-596478677
> Aborting the process is a fairly hard to debug error for such users who aren't familiar with low level code.

On deriving from `BaseException`, proposed in the same PR:

Source: https://github.com/PyO3/pyo3/pull/797#issuecomment-598456726
> This would mean that it would be _really_ rare for Python programs to catch this exception.

On re-raising a caught `PanicException` as a panic on its way back into Rust:

Source: https://github.com/PyO3/pyo3/pull/797#discussion_r405343846
> The idea is that unless caught a `panic!` should cause a stack unwind all the way until program exit (like it does without this PR).

Restated by the same maintainer in issue 2783 (unversioned):

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1328199121
> A Rust panic really is intended to be treated as a (graceful) crash, not as a user-space error.

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1328199121
> the choice to _not_ extend from `Exception` is deliberate so that panics are not accidentally caught.

And in issue 3918 (unversioned):

Source: https://github.com/PyO3/pyo3/issues/3918#issuecomment-1973234207
> The point is that Rust typically treats a panic as a fatal crash, and so we made a deliberate choice to inherit `BaseException` to model that same property.

Why the maintainers declined a Cargo feature that would change the base class (PR 3057, unversioned, not merged). `adamreichold` (`MEMBER`):

Source: https://github.com/PyO3/pyo3/pull/3057#issuecomment-1479891042
> a features are a complicated kind of interface interacting with dependency resolution in the dependency graph of a crate and having limited discoverability and debuggability.

`davidhewitt` (`MEMBER`):

Source: https://github.com/PyO3/pyo3/pull/3057#issuecomment-1480772951
> Adding a feature would then require you to go to _every_ package compiled with PyO3 which you use and request that they change their package to be shipped with this feature enabled

The same maintainer floated an environment variable instead, and named its cost:

Source: https://github.com/PyO3/pyo3/pull/3057#issuecomment-1480772951
> I don't love the idea of changing the type hierarchy based on an environment variable (Python type checkers would probably hate it)

**Inferred**

None.

**No stated rationale found**

Not applicable.

**Constraints**

- A panic must not unwind across the FFI boundary, so PyO3 catches it and raises an exception.
- Each extension module has its own type object, so Python code cannot name one shared `PanicException`; an extension can still export its own. Source for the first: a 2023 maintainer comment (`adamreichold`, `MEMBER`):

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1446842011
> That each PyO3 extension has their own type objects

At v0.30.1 the type is created at run time by `PyErr::new_type`, named under `pyo3_runtime`, and held in a static of the PyO3 crate. That each extension therefore has its own is Inferred, from each extension compiling its own copy of PyO3; the source does not state it:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/internal_tricks.rs
>         $crate::create_exception_type_object!(pyo3_runtime, $name, $base, Some($doc));

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/exceptions.rs
>                         $crate::PyErr::new_type(

The `pyo3_runtime` package in the repository at v0.30.1, and its only release on PyPI (0.0.1, uploaded 2023-09-12), contain only a version string; nothing in either defines `PanicException`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/pyo3-runtime/src/pyo3_runtime/__init__.py
> __version__ = "0.0.1"

PyPI's JSON for the project, which has no version, lists one release, 0.0.1, with a wheel and an sdist uploaded on 2023-09-12. "Only release" was counted from the whole listing; the quotes show its start and the first upload:

Source: https://pypi.org/pypi/pyo3-runtime/json
> "releases":{"0.0.1":[

Source: https://pypi.org/pypi/pyo3-runtime/json
> "upload_time_iso_8601":"2023-09-12T19:17:09.974565Z"

Each of the two files, fetched again by the author and saved with a manifest, has the SHA-256 that listing gives, and holds one `pyo3_runtime/__init__.py` of 22 bytes, `__version__ = "0.0.1"`.

- Issue 3519 ("Make `PanicException` exportable", closed as not planned by its author, wyfo, `CONTRIBUTOR`) records that an extension can already export the type; its author withdrew the premise:

Source: https://github.com/PyO3/pyo3/issues/3519#issuecomment-1774008988
> I totally forgot that it was possible to export `PanicException`

`davidhewitt` (`MEMBER`), on why one exception per extension does not serve users who catch panics, and on a plan for a shared one, which is not implemented at v0.30.1 (above):

Source: https://github.com/PyO3/pyo3/issues/3519#issuecomment-1774030629
> I think asking them to add exception catching for N different `PanicException` for all their N rust dependencies (some which they may not know about) is not a satisfying solution for them.

Source: https://github.com/PyO3/pyo3/issues/3519#issuecomment-1773376797
> Overall the plan which we came up with in #3073 was to publish `pyo3_runtime` on PyPI with a `PanicException`

`adamreichold` (`MEMBER`):

Source: https://github.com/PyO3/pyo3/issues/3519#issuecomment-1774454558
> So exporting it is a compromise giving control over its interpretation to downstream code instead of e.g. adjusting it via magic environment variables or build time flags.

- Requests to change the base class did not land: issue 2783 was closed by `mejrs` (`MEMBER`), PR 3057 was not merged, and issue 3918 was closed as not planned.

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1479726006
> I'm closing this again because I still believe inheriting from `BaseException` is the right thing to do.

**Costs and dissent**

Maintainer dissent. `konstin` (`MEMBER`) preferred to abort:

Source: https://github.com/PyO3/pyo3/pull/797#issuecomment-596452059
> I rather wanted to ask if we should forcefully exit (e.g. by abort) instead of raising an exception.

`birkenfeld` (`MEMBER`) doubted it would stay uncaught:

Source: https://github.com/PyO3/pyo3/pull/797#issuecomment-598690117
> If it's instrumental for safety that the exception isn't caught, we can't rely on that anyway.

The same maintainer later changed position:

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1446391695
> Our argument that broken internal state should lead to termination is basically void, since after all it *can be caught* and *will be caught* anyway, just with more workarounds and grumbling.

User dissent, issue 2783 (`NONE`):

Source: https://github.com/PyO3/pyo3/issues/2783
> Using a library that relies on `pyo3` in some application/service makes error handling problematic

A cost in tests. A user (`ngoldbaum`, `CONTRIBUTOR`), asserting on a panic under pytest, had to match on `BaseException`:

Source: https://github.com/PyO3/pyo3/issues/3918#issuecomment-4085776349
> But then I have to write code like this, because there's no way to import `PanicException`:

Source: https://github.com/PyO3/pyo3/issues/3918#issuecomment-4085776349
> with pytest.raises(BaseException, match="fastar::reader::ArchiveReader is unsendable"):

That holds for one shared exception; an extension may export its own (issue 3519, under Constraints). Whether the extension this user tested exports one was not checked.

A user (`mesner`, `NONE`) on worker pools that catch only `Exception`:

Source: https://github.com/PyO3/pyo3/issues/3918#issuecomment-1973335427
> So if I run a task in a multiprocessing.pool.map() (or variant) that calls a function that raises a pyo3 panic, the thread / process hangs.

**Unverified**

- That each extension's type object is its own at v0.30.1: Inferred from the code (see Constraints), not stated in it.
- Whether the extension in the user's report of 2026-03-18 exports its own `PanicException`.

## B. Python forms

How Python libraries and test tools turn a problem that production swallows or reports quietly into an error that fails a test. Pins: CPython `v3.14.10`, pytest `9.2.0`, python/peps at `4a98ef2d6cccc1d5c610166e5afba145f3690b0c`. Issue and pull request threads are unversioned; their API text is saved and quoted from its `body` field.

| Form | Sections |
| --- | --- |
| Warnings escalated to errors | B1 the `"error"` filter and pytest `-W error`, B2 PEP 565 and Development Mode |
| Logging errors | B3 CPython `raiseExceptions` and `handleError`, B4 pytest's `LogCaptureHandler` |
| Strict test doubles | B5 `unittest.mock` `spec`, `spec_set`, autospec and `seal` |
| An exception on another thread, or never retrieved | B6 `threading.excepthook`, `sys.unraisablehook` and pytest's plugins |

### B1. The `warnings` filter action `"error"`, and pytest `-W error` and `filterwarnings` (CPython v3.14.10; PEP 230 at peps `4a98ef2`; pytest 9.2.0)

The standard warnings filter can turn a warning into an exception raised at the `warnings.warn` call. pytest exposes the same filters per run, per configuration and per test. Read 2026-12-01.

**What it does**

The `"error"` action makes `warnings.warn` raise the warning as an exception, in place, at the call that issued it:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/warnings.rst
> turn matching warnings into exceptions

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/warnings.rst
>    In this case, the message text will be ``str(message)``. This function raises an
>    exception if the particular warning issued is changed into an error by the

pytest applies the configured filters around each test (`catch_warnings_for_item` in `src/_pytest/warnings.py`, with any `filterwarnings` marks on the item). Without `error`, a warning is collected and shown in a summary, and the test passes. With `-W error::UserWarning` the test fails at the `warnings.warn` line, as the how-to's own example output shows:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/how-to/capture-warnings.rst
> its own ``-W`` flag to control which warnings are ignored, displayed, or turned into

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/how-to/capture-warnings.rst
>     E       UserWarning: api v1, should use functions from v2

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/src/_pytest/warnings.py
>                     warnings.filterwarnings(*parse_warning_filter(arg, escape=False))

**The stated why**

Guido van Rossum, author of PEP 230 (per its header), proposing the filter with its `"error"` action:

Source: https://github.com/python/peps/blob/4a98ef2d6cccc1d5c610166e5afba145f3690b0c/peps/pep-0230.rst
> On the other hand, there are also situations conceivable where
> some or all warnings are better treated as errors.  For example,
> it may be a local coding standard that a particular deprecated
> feature should not be used.  In order to enforce this, it is
> useful to be able to turn the warning about this particular
> feature into an error, raising an exception (without necessarily
> turning all warnings into errors).

pytest's documentation gives a reason for showing deprecation warnings by default, which is showing, not failing:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/how-to/capture-warnings.rst
> This helps users keep their code modern and avoid breakages when deprecated warnings are effectively removed.

A pytest maintainer's practice, not a stated design reason: graingert (`MEMBER`), on pull request 8055, answering a user who asked how to make the thread and unraisable warnings fail:

Source: https://github.com/pytest-dev/pytest/pull/8055#issuecomment-748612139
> I like to use the most strict config I can:

**Inferred**

`"error"` fails in place only because a warning is raised synchronously in the caller's frame. It adds no new channel: it reuses the exception the call could already raise. A library that never calls `warnings.warn` is not made stricter by it.

**No stated rationale found**

For pytest's `-W` option and the `filterwarnings` setting themselves: the how-to at 9.2.0 describes them and gives no reason. The pytest changelog at 9.2.0 was searched for `filterwarnings` entries; none gives a reason for escalating to errors.

**Constraints**

The filter list is process-global; it uses a context variable only when `sys.flags.context_aware_warnings` is set (`warnings.rst` at the tag). Escalation is opt-in: the default filters print or ignore. pytest began capturing warnings in 3.1 (how-to).

**Costs and dissent**

The documentation says a warning already shown under a `once` or `default` rule will not be seen again, whatever the filters say, unless its registry has been cleared:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/warnings.rst
> raised because of a ``once``/``default`` rule, then no matter what filters are
> set the warning will not be seen again unless the warnings registry related to
> the warning has been cleared.

The implementation at the same tag clears that registry itself when the filters have changed. `filterwarnings`, `simplefilter`, `resetwarnings`, and entering or leaving `catch_warnings` each increment a filter version; `warn_explicit` clears a registry whose version is stale before it looks up the action, and an `"error"` action then raises. So escalating to `"error"` through those functions does make an earlier warning raise; the documentation does not say so. Showing a warning again under `once` differs between the two implementations, below.

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/_py_warnings.py
> def _filters_mutated_lock_held():
>     _wm._filters_version += 1

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/_py_warnings.py
>         if registry.get('version', 0) != _wm._filters_version:
>             registry.clear()
>             registry['version'] = _wm._filters_version

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/_py_warnings.py
>         if action == "error":
>             raise message

The C implementation clears a stale registry the same way:

Source: https://github.com/python/cpython/blob/v3.14.10/Python/_warnings.c
>     if (should_update_version) {
>         PyDict_Clear(registry);

The two implementations differ under `once`. The Python fallback records it in the module-level `onceregistry`, which no version change clears, so there the documentation's caveat still holds for showing a warning again under `once`:

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/_py_warnings.py
>             if _wm.onceregistry.get(oncekey):
>                 return

The C implementation records `once` in the registry the call supplies, which for `warnings.warn` is the `__warningregistry__` of the module the warning is attributed to, and uses its global once registry only when none is supplied. Either way the registry passes through the same version check, so after a filter change the warning is shown again under `once`:

Source: https://github.com/python/cpython/blob/v3.14.10/Python/_warnings.c
>     int rc = PyDict_GetItemRef(globals, &_Py_ID(__warningregistry__),

Source: https://github.com/python/cpython/blob/v3.14.10/Python/_warnings.c
>         if (_PyUnicode_EqualToASCIIString(action, "once")) {
>             if (registry == NULL || registry == Py_None) {
>                 registry = get_once_registry(interp);

Source: https://github.com/python/cpython/blob/v3.14.10/Python/_warnings.c
>     rc = already_warned(interp, registry, altkey, 1);

`warnings` uses the C functions when `_warnings` can be imported:

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/warnings.py
>     # Try to use the C extension, this will replace some parts of the
>     # _py_warnings implementation imported above.

Third-party warnings make a blanket `error` fail tests the user cannot fix, and pytest documents ignore filters for that case:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/how-to/capture-warnings.rst
> Sometimes it is useful to hide some specific deprecation warnings that happen in code that you have no control over

A third party's view (vstinner, `NONE` on pytest; a CPython core developer by his own description), on issue 5299:

Source: https://github.com/pytest-dev/pytest/issues/5299#issuecomment-504367348
> It's like trying to run a test suite using -Werror... good luck with that :-)

**Unverified**

That CPython v3.14.10 behaves as its source reads: the source was read, not run at the tag. During review the behaviour was observed on a local CPython 3.14.8, for both `default` and `once` followed by `error`. During the triage of the first review's second round, on a conda-forge build of CPython 3.14.10, a warning shown under `once` was shown again under `once` after a `filterwarnings` call with the C module, through both `warn` and `warn_explicit` with no registry, and not shown again with the Python fallback, forced by blocking `_warnings`.

### B2. PEP 565 and Python Development Mode (PEP 565 at peps `4a98ef2`; CPython v3.14.10 `devmode.rst`)

Two standard-library choices to show more in development and test than in a deployed program. Neither turns a warning into an error by default. Read 2026-12-01.

**What it does**

PEP 565 (Python 3.7) adds `default::DeprecationWarning:__main__` to the default filters, and recommends that test runners enable all warnings with the `default` action (print once per location), not `error`:

Source: https://github.com/python/peps/blob/4a98ef2d6cccc1d5c610166e5afba145f3690b0c/peps/pep-0565.rst
>     if not sys.warnoptions:
>         warnings.simplefilter("default")

Development Mode (`-X dev`) adds a `default` warning filter, among other checks. Errors are a separate opt-in:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/devmode.rst
>   Use the :option:`-W error <-W>` command line option or set the
>   :envvar:`PYTHONWARNINGS` environment variable to ``error`` to treat warnings
>   as errors.

**The stated why**

Alyssa Coghlan, author of PEP 565 (per its header). Production hides deprecation warnings because the end user cannot act on them, and hiding them everywhere meant the audience that could act never saw them:

Source: https://github.com/python/peps/blob/4a98ef2d6cccc1d5c610166e5afba145f3690b0c/peps/pep-0565.rst
> Even when ``devtool`` is a tool specifically for Python programmers, this is not
> a particularly useful warning, as it will be shown on every invocation, even
> though the main helpful step an end user can take is to report a bug to the
> developers of ``devtool``.

Source: https://github.com/python/peps/blob/4a98ef2d6cccc1d5c610166e5afba145f3690b0c/peps/pep-0565.rst
> In these cases, ``DeprecationWarning`` ended up become almost entirely
> equivalent to ``PendingDeprecationWarning``: it was simply never seen at all.

The CPython documentation, on why Development Mode's checks are not on by default:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/devmode.rst
> The Python Development Mode introduces additional runtime checks that are too
> expensive to be enabled by default. It should not be more verbose than the
> default if the code is correct; new warnings are only emitted when an issue is
> detected.

The warnings documentation, to authors of test runners:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/warnings.rst
> Developers of test runners for Python code are advised to instead ensure that
> *all* warnings are displayed by default for the code under test, using code
> like::

**Inferred**

None.

**No stated rationale found**

For why PEP 565 recommends `default` rather than `error` for test runners: not stated in the PEP, read in full at the pin. The PEP's resolution message on mail.python.org (unversioned) was not fetched.

**Constraints**

Interpreter-wide default filters. The split is by audience (`__main__` against imported modules; a test run against a deployed program), not by a separate API. A test runner that does not override the defaults inherits the production ones.

**Costs and dissent**

The PEP lists what it leaves unsolved, subprocesses among them:

Source: https://github.com/python/peps/blob/4a98ef2d6cccc1d5c610166e5afba145f3690b0c/peps/pep-0565.rst
> * The default ``unittest`` test runner does not currently report deprecation
>   warnings in subprocesses, as the warnings filter override is applied directly

pytest chose otherwise in one respect, and said why:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/how-to/capture-warnings.rst
>     Also pytest doesn't follow :pep:`565` suggestion of resetting all warning filters because
>     it might break test suites that configure warning filters themselves

**Unverified**

Who introduced Development Mode, and the discussion behind it: the documentation says only `versionadded:: 3.7`.

### B3. CPython `logging.raiseExceptions` and `Handler.handleError` (CPython v3.14.10)

What the standard library does with an error raised while a handler emits a record: the production baseline for B4. Read 2026-12-01.

**What it does**

`StreamHandler.emit` catches any `Exception` other than `RecursionError` and calls `handleError`. With `raiseExceptions` true (the default), `handleError` **prints** a traceback to standard error and does not re-raise. With it false, `handleError` is silent:

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/logging/__init__.py
>         except Exception:
>             self.handleError(record)

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/logging/__init__.py
>         if raiseExceptions and sys.stderr:  # see issue 13807

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/howto/logging.rst
> set, a traceback is printed to :data:`sys.stderr`. If not set, the exception is
> swallowed.

The module comment says such exceptions "should be propagated". Of the sites read, the flag makes logging raise to the caller in two: `Logger.log` with a level that is not an integer, and `shutdown()`:

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/logging/__init__.py
>             if raiseExceptions:
>                 raise TypeError("level must be an integer")

**The stated why**

The logging documentation (its `moduleauthor` line and the how-to's `:Author:` both name Vinay Sajip):

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/howto/logging.rst
> The logging package is designed to swallow exceptions which occur while logging
> in production. This is so that errors which occur while handling logging events
> - such as logging misconfiguration, network or other similar errors - do not
> cause the application using logging to terminate prematurely.

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/howto/logging.rst
>    The default value of :data:`raiseExceptions` is ``True``. This is
>    because during development, you typically want to be notified of any
>    exceptions that occur. It's advised that you set :data:`raiseExceptions` to
>    ``False`` for production usage.

**Inferred**

"Notified" here means a printed traceback. For an error a handler passes to `handleError`, as `StreamHandler.emit` does, the logging call returns normally in both modes, so a test sees the problem only if it reads standard error. `Handler.handle` itself catches nothing: an exception from a handler's filter, or from an `emit` that does not call `handleError`, reaches the logging call whatever the flag:

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/logging/__init__.py
>         This method should be called from handlers when an exception is
>         encountered during an emit() call.

**No stated rationale found**

For why the development value prints rather than re-raises: not in the docstring, `logging.rst` or the how-to at the tag. The CPython tracker was not searched.

**Constraints**

One process-global flag governs every handler that reports through `handleError`. The default is the development value, and the documentation advises production to change it.

**Costs and dissent**

pytest (B4) found the printed traceback invisible in tests and chose to raise instead.

**Unverified**

Propagation from a raising `emit` was observed during review on a local CPython 3.14.8, not v3.14.10; the claim rests on the pinned source.

### B4. pytest `LogCaptureHandler.handleError` (pytest 9.2.0; since 6.0.0rc1, pull request 7231)

pytest's log capture re-raises an error that reaches its `handleError`, where the standard library's `handleError` prints and carries on. Read 2026-12-01.

**What it does**

`LogCaptureHandler` subclasses `StreamHandler`. Its `handleError` re-raises the current exception while `logging.raiseExceptions` is true:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/src/_pytest/logging.py
>     def handleError(self, record: logging.LogRecord) -> None:
>         if logging.raiseExceptions:
>             # Fail the test if the log message is bad (emit failed).
>             # The default behavior of logging is to print "Logging error"
>             # to stderr with the call stack and some extra details.
>             # pytest wants to make such mistakes visible during testing.
>             raise  # noqa: PLE0704

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/changelog.rst
>   You may suppress this behavior temporarily or permanently by setting
>   ``logging.raiseExceptions = False``.

**The stated why**

bluetech (`MEMBER`) wrote pull request 7231, merged 2020-05-22. No project file at 9.2.0 names his role, so it is GitHub's association. Line breaks collapsed: the body uses CRLF.

Source: https://github.com/pytest-dev/pytest/pull/7231
> For regular programs this behavior makes sense, a bad log message
> shouldn't take down the program. But during tests, it is better not to
> skip over such mistakes, but propagate them to the user.

The changelog entry:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/changelog.rst
>   Previously, such a mistake would cause an error to be printed to stderr, which
>   is not displayed by default for passing tests. This change makes the mistake
>   visible during testing.

**Inferred**

From the source at the pins, not run: the re-raise passes out of `StreamHandler.emit`, `Handler.handle`, `Logger.callHandlers` and the logger method, so the test sees the exception at its own logging call, in place. Handlers later in the list do not receive that record. Turning `raiseExceptions` off restores the production behaviour for the whole process.

**No stated rationale found**

For why the switch reuses `logging.raiseExceptions` rather than a pytest option: not in pull request 7231's body, reviews, review comments or issue comments, nor in issue 6433 and its comments.

**Constraints**

The behaviour depends on a process-global flag. It shipped in 6.0.0rc1 (changelog, issue 6433).

**Costs and dissent**

It surfaced existing bugs in users' code during the 6.0 pre-release (The-Compiler, `MEMBER`, on issue 7447):

Source: https://github.com/pytest-dev/pytest/issues/7447#issuecomment-656662483
> (it's #7231 which made it show up, it was there before)

It breaks tests that log bad records on purpose. A user (vallsv, `NONE`):

Source: https://github.com/pytest-dev/pytest/issues/14603#issuecomment-4707909507
> But it was done in purpose to check incorrect calls. To make sure that a custom handler is resilient to any problems.

The maintainers kept the behaviour (RonnyPfannschmidt, `MEMBER`):

Source: https://github.com/pytest-dev/pytest/issues/14603#issuecomment-4727112156
> Just make a unittest that hands it the pathological records

**Unverified**

None.

### B5. `unittest.mock`: `spec`, `spec_set`, `create_autospec` and `seal` (CPython v3.14.10)

The standard library's mock can refuse an unknown attribute or a wrongly shaped call at the point of use, at several levels of strictness. Read 2026-12-01.

**What it does**

With `spec`, getting an attribute not on the spec raises `AttributeError` at the access; `spec_set` also refuses setting one:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
>       Accessing any attribute not in this list will raise an :exc:`AttributeError`.

A call with the wrong signature raises `TypeError` at the call only under autospec. A plain `spec` uses the signature only to match calls in assertions: in the source, `__call__` calls a stub `_mock_check_sig` that does nothing, and only `create_autospec` replaces it:

Source: https://github.com/python/cpython/blob/v3.14.10/Lib/unittest/mock.py
>     def _mock_check_sig(self, /, *args, **kwargs):
>         # stub method that can be replaced with one with a specific signature
>         pass

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
>     will have their arguments checked and will raise a :exc:`TypeError` if they are
>     called with the wrong signature. For mocks

`seal` (3.7) stops new child mocks being created on access. Since 3.5, a misspelt `assert*` name raises unless `unsafe=True` is passed:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
>     Before 3.5, tests with a typo in the word assert would silently pass when they should
>     raise an error. You can still achieve this behavior by passing ``unsafe=True`` to Mock.

**The stated why**

The `unittest.mock` documentation, whose `moduleauthor` line names Michael Foord. The "Autospeccing" section:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
> :class:`Mock` is a very powerful and flexible object, but it suffers from a flaw which
> is general to mocking. If you refactor some of your code, rename members and so on, any
> tests for code that is still using the *old api* but uses mocks instead of the real
> objects will still pass. This means your tests can all pass even though your code is
> broken.

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
> This ensures that your mocks will fail in the same way as your production
> code if they are used incorrectly:

**Inferred**

None.

**No stated rationale found**

For why a plain `spec` does not check signatures at the call: not in `unittest.mock.rst` or `mock.py` at the tag. The CPython tracker searches `autospec default in:title` and `"autospec" "by default"` found no thread on it.

**Constraints**

Strictness is opt-in on a permissive default: `Mock` accepts any attribute and any call. The strict form fails in place with the exception type the real object would raise (`AttributeError`, `TypeError`), but not always where the real object would. Autospeccing a class rejects instance attributes set in `__init__`, which a real instance has, and leaves a member whose class value is `None` an ordinary, permissive mock. The documentation offers class attributes as defaults, or an instance as the spec, as workarounds.

**Costs and dissent**

The documentation names the costs, and gives them as the reason autospec is not the default:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
> This isn't without caveats and limitations however, which is why it is not
> the default behaviour. In order to know what attributes are available on the
> spec object, autospec has to introspect (access attributes) the spec. As you
> traverse attributes on the mock a corresponding traversal of the original
> object is happening under the hood. If any of your specced objects have
> properties or descriptors that can trigger code execution then you may not be
> able to use autospec.

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
> *autospec* can't know about any dynamically created attributes and restricts
> the api to visible attributes.

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
> autospec doesn't use a spec for members that are set to ``None``.

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/unittest.mock.rst
> Note that this is another reason why you need integration tests as well as
> unit tests.

**Unverified**

The plain-`spec` behaviour at the call was also observed on a local interpreter, Python 3.9.6, not v3.14.10; the claim rests on the pinned source.

### B6. An exception on another thread, or never retrieved: `threading.excepthook`, `sys.unraisablehook`, and pytest's `threadexception` and `unraisableexception` plugins (CPython v3.14.10; pytest 9.2.0, added in 6.2.0 by pull request 8055)

The default hooks print to standard error. pytest replaces them, collects what they receive and reports it after each test phase as a warning. The test fails only when warnings are errors. Read 2026-12-01.

**What it does**

CPython's default thread hook prints the exception, and the thread ends. The unraisable hook covers an exception that has no caller, such as one raised in a destructor:

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/threading.rst
>    If *exc_type* is :exc:`SystemExit`, the exception is silently ignored.
>    Otherwise, the exception is printed out on :data:`sys.stderr`.

Source: https://github.com/python/cpython/blob/v3.14.10/Doc/library/sys.rst
>    Called when an exception has occurred but there is no way for Python to
>    handle it. For example, when a destructor raises an exception or during
>    garbage collection (:func:`gc.collect`).

pytest installs its hooks at configure time and queues what they receive. At the end of each phase (setup, call, teardown) it issues `PytestUnhandledThreadExceptionWarning` or `PytestUnraisableExceptionWarning`. By default the test passes and the warning shows in the summary. Under `-W error` the warning is raised from that phase's hook, with the original exception as its cause. Either way the report comes after the fact, not at the call in the thread:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/src/_pytest/threadexception.py
>                 # This except happens when the warning is treated as an error (e.g. `-Werror`).

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/how-to/failures.rst
> conditions and issues a warning that is visible in the test run summary.

pytest does not join threads still running when the session ends, so their exceptions are missed:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/src/_pytest/threadexception.py
>             # We don't join threads here, so exceptions raised from any
>             # threads still running by the time _threading_atexits joins them
>             # do not get captured (see #13027).

**The stated why**

bluetech (`MEMBER`) wrote pull request 8055, which added both plugins and this documentation paragraph:

Source: https://github.com/pytest-dev/pytest/blob/9.2.0/doc/en/how-to/failures.rst
> Both types of exceptions are normally considered bugs, but may go unnoticed
> because they don't cause the program itself to crash. Pytest detects these

Source: https://github.com/pytest-dev/pytest/pull/8055#issuecomment-744251919
> Previously the `ValueError` would go unnoticed, since the test does pass and the output is captured. Now pytest issues a `PytestUnraisableExceptionWarning` warning for this test, so you can better notice the `ValueError` problem.

Before the pull request, bluetech left the choice between a warning and a failure as an open question on issue 5299, and RonnyPfannschmidt (`MEMBER`) answered:

Source: https://github.com/pytest-dev/pytest/issues/5299#issuecomment-625745570
> - What to do when a hook is triggered - failure, error, warning, make it configurable?

Source: https://github.com/pytest-dev/pytest/issues/5299#issuecomment-625773808
> i think it should be configurable

A third party's reason for warning rather than failing (vstinner, `NONE` on pytest). It is not a pytest author's stated why:

Source: https://github.com/pytest-dev/pytest/issues/5299#issuecomment-504367348
> I would suggest to only emit warnings, not get the tests fail, by default. Otherwise, I'm sure that many projects will be able to run their test suite anymore :-)

**Inferred**

A warning that fails only under `-W error` reuses B1's mechanism. The failure is attributed to the phase in which the hook ran, which can belong to a later test than the one that started the thread.

**No stated rationale found**

For why pytest chose a warning over a failure by default: no pytest author states it. Looked in pull request 8055's body, issue comments, review comments and reviews, in issue 5299 and its comments, and in `how-to/failures.rst` and the changelog at 9.2.0. CPython pull request 13515, which added `threading.excepthook`, gives no reason for printing by default.

**Constraints**

The hooks are process-global, so pytest installs them once per session. Collection is per phase, so a report is attributed to a phase, not to a call. A thread that has not finished when its test ends reports later or not at all.

**Costs and dissent**

Overhead, from bluetech in pull request 8055:

Source: https://github.com/pytest-dev/pytest/pull/8055
> Performance-wise this adds about 3% to the pure pytest overhead, which seems fine.

**Unverified**

Issue 13027, on threads not joined, was not read; the claim rests on the source comment.

## C. Strict options, and the Prometheus comparison

A switch that makes one library stricter (C1 to C4), the maintainer's comparison with the Prometheus client checked (C5 and C6), and what primary sources say Rust and Python users expect of a test fake (C7). Roles given as GitHub's `author_association` are that field's value today, not necessarily at the time of the comment.

### C1. The OpenTelemetry specification, error handling (v1.63.0)

The cross-language specification's rules for errors in the OpenTelemetry API and SDK, including the clause that lets users configure a stricter handler. Read 2026-12-01.

**What it does**

The default is to swallow. Throwing at run time is forbidden, misuse by end users included; failing fast is allowed only at initialisation:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> OpenTelemetry implementations MUST NOT throw unhandled exceptions at runtime.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> 1. API methods MUST NOT throw unhandled exceptions when used incorrectly by end users.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> 2. The API or SDK MAY _fail fast_ and cause the application to fail on initialization, e.g. because of a bad user config or environment, but MUST NOT cause the application to fail later at runtime, e.g. due to dynamic config settings received from the Collector.

A configurable handler is a MUST, and the one exception to those rules. The environment named is "staging"; neither "testing" nor "tests" appears in the file:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> SDK implementations MUST allow end users to change the library's default error handling behavior for relevant errors.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> Note that configuring a custom error handler in this way is the only exception to the basic error handling principles outlined above.

The mechanism is left to each language:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> The mechanism by which end users set or register a custom error handler should follow language-specific conventions.

The file gives two examples, which it calls illustrations, and neither raises. Go registers a handler that prints or ignores errors through a package-level setter. Java routes errors through `java.util.logging`, and its example registers a filter that drops exporter errors, in the example's words, on the `BatchSpanProcessor`:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
>     opentelemetrysdk.SetHandler(IgnoreExporterErrorsHandler{})

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> ## Registering the custom filter on the BatchSpanProcessor

**The stated why**

For swallowing, the specification itself (the OpenTelemetry specification group, no individual author):

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> We assume that users would prefer to lose telemetry data rather than have the library significantly change the behavior of the instrumented application.

For the strict option, the next sentence of the same section:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/error-handling.md
> Application developers may want to run with strict error handling in a staging environment to catch invalid uses of the API, or malformed config.

The clause entered in pull request 153 (SergeyKanzhelev, `MEMBER`, merged 2019-10-14) as a MAY:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/57978d540e5a657b007b3d612cfa35949ae120ba/specification/error-handling.md
> SDK authors MAY supply settings that allow end users to change the library's default error handling behavior.

In its review, c24t (`MEMBER`) proposed naming tests, and that a strict mode stop suppressing errors. The pull request's author declined to standardise it then, so "during tests" was not adopted:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r330261829
> When this option is enabled, the SDK MUST NOT suppress errors or return placeholder objects.

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r330261829
> Application developers may also want to run with strict error handling during tests, or in a staging environment, to catch invalid uses of the API, or malformed config.

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/153#discussion_r330280985
> If we want to standardize this I'd suggest to have a separate work stream on it. "MAY" can be enough for a first iteration

Pull request 757 (MitchellDumovic, `CONTRIBUTOR`, merged 2020-08-07) made it a MUST. Its body, and the issue behind it, speak of reporting errors:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/757
> Make a customizable error handler for non-recoverable errors a "MUST" requirement for all languages.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/696#issuecomment-658239281
> The request was to simply define an error reporting delegate pattern, which defaults to logging to standard out, or the equivalent default in every language.

(tedsuo, `CONTRIBUTOR`, reporting the specification meeting.)

**Inferred**

The only stated reason for a strict mode names a staging environment, and the MUST added in pull request 757 was argued for as error reporting, a delegate that logs, not as failing fast. The specification calls a configured custom handler "the only exception" to its basic principles, and those include the rule against throwing at run time, so it does not forbid a strict handler that throws. It does not say what such a handler may do, or whether an error it raises would reach the call that caused it. The specification leaves where and at what scope a handler is registered to each language, and its two examples differ: a package-level setter in Go, a filter on one component in Java. Neither the text nor the examples make the handler a separate implementation for tests.

**No stated rationale found**

For whether a strict handler may throw at the call site: not in `error-handling.md` at v1.63.0 or at `57978d5`, the bodies and comments of pull requests 153 and 757, or issue 696. A search of `open-telemetry/oteps` for "error handler" returned no results, and one for "strict error handling" returned eight unrelated proposals (titles only).

**Constraints**

A library loaded into other people's applications. Its basic principles promise no throws at run time, and safe defaults for bad arguments; a configured custom handler is the one stated exception to them. Its default failure model is to lose telemetry rather than disturb the application, and to fail fast only at start. The handler went from MAY (2019, pull request 153) to MUST (2020, pull request 757); the strict sentence is unchanged since 2019.

A second file of the specification at the same tag sets out its principles on blocking:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/performance.md
> Library should not block end user application by default.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/performance.md
> The OpenTelemetry client could block the end user application when it shut down.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/performance.md
> If the OpenTelemetry client supports an explicit flush operation, it could block also.

**Costs and dissent**

c24t's stricter proposal, no suppression and tests named, was deferred to "a separate work stream" and does not appear at v1.63.0.

**Unverified**

Whether any SDK implements a handler that throws into application code; C2 and C3 read two SDKs.

### C2. OpenTelemetry Rust, `global::set_error_handler` (present at opentelemetry-0.26.0, removed in 0.27.0, absent at opentelemetry-0.33.1)

The Rust SDK's configurable handler, and its removal. Read 2026-12-01.

**What it does**

At 0.26.0 a global callback received each internal error; with none set, errors went to standard error. The callback returns nothing:

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.26.0/opentelemetry/src/global/error_handler.rs
>     F: Fn(Error) + Send + Sync + 'static,

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.26.0/opentelemetry/src/global/error_handler.rs
> /// Writes to stderr if unset.

Pull request 2260 removed it. Internal errors now go through the `otel_*` macros as `tracing` events. A search of the 0.33.1 source for `set_error_handler`, `fn handle_error` and `ErrorHandler` finds nothing:

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/CHANGELOG.md
>   - Removed `global::set_error_handler` and `global::handle_error`.

**The stated why**

lalitb (`MEMBER`), author of issue 2175 and pull request 2260:

Source: https://github.com/open-telemetry/opentelemetry-rust/issues/2175
> - Internal logs support is now available (#2128), and it would make sense to use it for internal errors.

**Inferred**

A user wanting strict behaviour from the 0.26.0 hook had only `Fn(Error)`, which returns nothing, so failing the caller meant panicking inside the callback. No source documents that use. From the 0.26.0 source, read and not run: such a panic reaches the application's call only where the SDK reports on that call's thread. Ending a span hands it to the batch processor on the same thread, which reports a full queue from there; the periodic metric reader reports export errors from a task it spawns:

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.26.0/opentelemetry-sdk/src/trace/span_processor.rs
>         let result = self.message_sender.try_send(BatchMessage::ExportSpan(span));

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.26.0/opentelemetry-sdk/src/metrics/periodic_reader.rs
>             self.runtime.spawn(Box::pin(async move {

**No stated rationale found**

For strict use of the hook: none in `error_handler.rs` at 0.26.0, in pull request 2260 or in issue 2175, bodies and comments.

**Constraints**

The hook was process-global (`static GLOBAL_ERROR_HANDLER`), not per provider.

**Costs and dissent**

The author named the loss in the issue itself:

Source: https://github.com/open-telemetry/opentelemetry-rust/issues/2175
> - Current downside: it won’t be possible to register a custom handler for errors at this time. However, plan is to add support for registering custom handlers for internal logs.

A user (mdecimus, `NONE`) objected after migrating, and cijothomas (`MEMBER`) agreed more was needed:

Source: https://github.com/open-telemetry/opentelemetry-rust/pull/2260#issuecomment-2897942343
> The `otel_*` macros seem to support only `tracing` which is an issue for us as we do not use it.

Source: https://github.com/open-telemetry/opentelemetry-rust/pull/2260#issuecomment-2898956720
> Yes, we just started with tracing, and more improvements are needed, including providing a different feature-flag, that'd fire callbacks instead of using `tracing`.

**Unverified**

Whether the callback feature promised there exists after 0.33.1, and whether removing the handler conforms to C1's MUST: no source examined says.

### C3. OpenTelemetry Python, `GlobalErrorHandler` (v1.45.2)

The Python SDK's configurable handler. Read 2026-12-01, from source, not run.

**What it does**

A context manager. An exception raised inside it goes to handlers registered through the `opentelemetry_error_handler` entry point; with none matching, the default logs. Each handler's call is wrapped in `except Exception`, which logs, and `__exit__` returns `True`, which suppresses the original exception:

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.45.2/opentelemetry-sdk/src/opentelemetry/sdk/error_handler/__init__.py
> exception to standard logging, the exception won't be raised any further.

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.45.2/opentelemetry-sdk/src/opentelemetry/sdk/error_handler/__init__.py
>                 except Exception as error_handling_error:

A search of the v1.45.2 source for `GlobalErrorHandler` finds it only in this module, its tests and a documentation example: no SDK code path at that tag reports into it.

**The stated why**

ocelotl (`CONTRIBUTOR`), author of pull request 1080 and of issue 1079, which cites the specification's issue 696:

Source: https://github.com/open-telemetry/opentelemetry-python/pull/1080
> Add a global error handler. This object allows users to pass exceptions to pre-registered error handlers.

A reviewer's reading, not the author's: ffe4 (`CONTRIBUTOR`):

Source: https://github.com/open-telemetry/opentelemetry-python/pull/1080#issuecomment-692499872
> At least the spec only talks about enabling strict error handling, so I think we should keep it simple.

**Inferred**

A handler that raises an `Exception` subclass has it caught and logged, and the original exception is suppressed, so through this path an error does not leave the `with` block.

**No stated rationale found**

For catching a handler's own exception: none in the module docstring, or in pull request 1080's body or the comments that mention raising, strictness, suppression or propagation.

**Constraints**

Handlers are found through package entry points, so they are process-wide.

**Costs and dissent**

None found in pull request 1080.

**Unverified**

Whether any contributed instrumentation reports into it; that repository was not read.

### C4. Mockito `Strictness` (v5.25.0)

A Java mocking library whose mocks can be lenient, warn or fail: one test double with a strictness option. Read 2026-12-01.

**What it does**

Three levels on one enum, chosen per test class or session, per mock (since 4.6.0) or per stubbing (`lenient()`):

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/quality/Strictness.java
>  *     <li>{@link Strictness#STRICT_STUBS} - ensures clean tests, reduces test code duplication, improves debuggability.

`STRICT_STUBS` fails in two places. In place, at the mocked call made by the code under test (`PotentialStubbingProblem`): when no stubbing matches the call, and another stubbing of a method with the same name is still unused, is not lenient, and was made in a different source file from the call; one made in the same file is taken to be test code and is not flagged. And after the fact, when the session ends, for stubs never used (`UnnecessaryStubbingException`):

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/internal/junit/DefaultStubbingLookupListener.java
>  * Fails early if stub called with unexpected arguments, but only if current strictness is set to STRICT_STUBS.

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/internal/junit/DefaultStubbingLookupListener.java
>                     // If stubbing and invocation are in the same source file we assume they are in
>                     // the test code,
>                     // and we don't flag it as mismatch:

The exception's javadoc lists what a mismatch typically indicates. The third case is not a mistake:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/exceptions/misusing/PotentialStubbingProblem.java
>  *     <li>Intentional use of stubbed method with different argument, either in the test (more stubbing) or in code under test</li>

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/internal/stubbing/UnusedStubbingReporting.java
>         return !stubbing.wasUsed() && stubbing.getStrictness() != Strictness.LENIENT;

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/MockitoSession.java
>      * It detects unused stubbings and may throw {@link UnnecessaryStubbingException}

`WARN` prints the same findings to the console; `LENIENT` adds nothing. The default differs by entry point at v5.25.0: the JUnit 4 rule defaults to `WARN`; the JUnit 5 extension and `MockitoSession` default to `STRICT_STUBS`:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/junit/MockitoJUnit.java
>         return new JUnitRule(Plugins.getMockitoLogger(), Strictness.WARN);

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-extensions/mockito-junit-jupiter/src/main/java/org/mockito/junit/jupiter/MockitoExtension.java
>         this(Strictness.STRICT_STUBS);

The framework calls itself loose by default, meaning a mock needs no expectations set beforehand:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/Mockito.java
>  * Mockito is a "loose" mocking framework by default.

**The stated why**

mockitoguy (`MEMBER`), in issue 769, which introduced the feature and is still open:

Source: https://github.com/mockito/mockito/issues/769
> Strict stubbing would promote the warning into an exception, making the test fail fast and improve debuggability / productivity.

The Mockito javadoc (the project's authors, no one named), on why strictness is added to a loose framework:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/Mockito.java
>  * Being "loose" by default makes Mockito tests harder to debug at times.

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/Mockito.java
>  * Ideally, tests failures are immediately obvious and don't require debugger to identify the root cause.

On why the framework stays loose by default, which is a separate matter from strict stubbing, the same javadoc passage:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/Mockito.java
>  * This is intentional and it improves the quality of tests by forcing users to be explicit about what they want to stub / verify.

mockitoguy (`MEMBER`), in issue 1097 (open), the design note for "strict mocks", a level not in `Strictness` at v5.25.0. As proposed, it fails immediately on an unstubbed call to a method that returns a value, not on a `void` one:

Source: https://github.com/mockito/mockito/issues/1097
> Strict mocks offer better debuggability in certain scenarios, however overusing strict mocks leads to overspecified, brittle tests.

Source: https://github.com/mockito/mockito/issues/1097
> unstubbed, non-void method fails immediately with "I am unstubbed!" exception

His reason for leaving `void` methods out, in the same note:

Source: https://github.com/mockito/mockito/issues/1097
> Mockito API makes clear distinction between stubbing (typically non-void methods) and verification (typically void methods). It is a design choice to drive clarity and understanding of ASK vs TELL style interactions (this design spec does not explain this topic further). Unless we hear more feedback, we want the strict mock to only fail early on non-void methods.

On why a warning level exists, and why it is not recommended:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/quality/Strictness.java
>  *       Introduced originally with Mockito 2 because console warnings was the only compatible way of adding such feature.</li>

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/quality/Strictness.java
>      * Recommended only if you cannot use {@link #STRICT_STUBS} because console output is ignored most of the time.

On why the JUnit 4 runner is not strict by default:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/junit/MockitoJUnitRunner.java
>  *      is because it would have been an incompatible change

On accepting false failures from the check in place:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/exceptions/misusing/PotentialStubbingProblem.java
>  * False negative signal for edge cases is a trade-off for general improvement of productivity.

**Inferred**

The failure in place is an exception thrown from the mock into the code under test, so code under test that catches broad exceptions could absorb it; the check at the end of the session cannot be absorbed that way. None of the Mockito files read at v5.25.0 discusses this. In issue 1097, the open design note for "strict mocks" (a level not in `Strictness` at v5.25.0), a commenter (Marcono1234, `CONTRIBUTOR`) raised the same risk for that level's exception and proposed a check afterwards as well. It is a proposal, not the authors' stated why, and no member replied to it:

Source: https://github.com/mockito/mockito/issues/1097#issuecomment-2254664394
> So that even in case the user code accidentally discarded the Mockito exception (for example only logged it), the test would still fail in the end.

**No stated rationale found**

For why the JUnit 5 extension defaults to `STRICT_STUBS` while the JUnit 4 rule stays at `WARN`: none in the javadoc of `MockitoExtension`, `MockitoJUnit` or `MockitoJUnitRunner` at v5.25.0. The extension's introducing pull request was not read.

**Constraints**

A library for tests only: a mock never runs in production, so strictness changes only how a test fails. It was lenient in 1.x; `WARN` and the strict runner came in 2.x, `STRICT_STUBS` in 2.3.0 and strictness per mock in 4.6.0.

**Costs and dissent**

For the JUnit 4 runner and rule, a planned strict default never arrived; both statements remain in the source at v5.25.0:

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/quality/Strictness.java
>  *       Planned as default for Mockito v4.

Source: https://github.com/mockito/mockito/blob/v5.25.0/mockito-core/src/main/java/org/mockito/junit/MockitoJUnitRunner.java
>  * detects <strong>stubbing argument mismatches</strong> and is planned to be the default in Mockito v3.

Users in issue 769 objected to false positives and to the differing defaults. A user (Druckles, `NONE`):

Source: https://github.com/mockito/mockito/issues/769#issuecomment-424744236
> Upon reflection, my issue lies more with the fact that `MockitoExtension` is set to `STRICT_STUBS` by default, while Mockito's default behaviour is not.

A contributor (TimvdLippe, `CONTRIBUTOR`), in the same thread:

Source: https://github.com/mockito/mockito/issues/769#issuecomment-432411147
> The root issue here is that Mockito does not know what a proper invocation is and what is a "we are stubbing right now and are invoking this method"-invocation.

mockitoguy (`MEMBER`), on configuring the two checks separately:

Source: https://github.com/mockito/mockito/issues/769#issuecomment-442155070
> I like the idea of separately configurable PotentialStubbingProblems and UnnecessaryStubbings. However, I'm not sure if we can pull it off while keeping the API simple.

In issue 1097, a commenter (Marcono1234, `CONTRIBUTOR`) disputed leaving `void` methods out, giving an unexpected `close()` on a mocked `Closeable` as the case, and asked at least for a setting. No member replied:

Source: https://github.com/mockito/mockito/issues/1097#issuecomment-2254664394
> `void` methods are usually expected to have some side-effect, so it is helpful to notice when such a method is called unexpectedly.

Source: https://github.com/mockito/mockito/issues/1097#issuecomment-2254664394
> So even if you decide to not let this strict mode fail for unstubbed `void` methods by default, having a setting to enable this would probably still be useful.

**Unverified**

That a plain `mock()` with no runner, rule, session or setting per mock applies no strictness checks; that mockitoguy is Szczepan Faber (from the issue's link text, not a project file).

### C5. Prometheus `prometheus_client` for Python (v0.26.0)

The official Python client, checked against the maintainer's comparison. Read 2026-12-01.

**What it does**

A test asserts after the fact: it builds a registry, runs the code, and reads a collected value back with `get_sample_value`, which returns `None` if no sample matches:

Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/registry.py
>         This is inefficient, and intended only for use in unittests.

There is no test mode that fails in place. The failures in place belong to the production API, the same in tests and in production: `labels()` raises `ValueError` on a wrong label count or wrong label names, and `inc()` on a negative amount:

Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/metrics.py
>                 raise ValueError('Incorrect label count')

Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/metrics.py
>             raise ValueError('Counters can only be incremented by non-negative amounts.')

Label values are not validated: each is converted with `str()`:

Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/metrics.py
>             str_labelvalues = tuple(str(l) for l in labelvalues)

**The stated why**

The docstring is in the client's first commit (`7ec4d00`, 2015-02-04, by Brian Brazil, that commit's author). It states a purpose, not a reason:

Source: https://github.com/prometheus/client_python/blob/7ec4d00ea72ebeba4f3ce72e78a84e8d20c6f659/prometheus_client/__init__.py
>     This is inefficient, and intended only for use in unittests.

The Prometheus guidelines for every client library (prometheus/docs, no individual author) encourage it, and name this method:

Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md
> Client libraries are ENCOURAGED to offer ways that make it easy for users to
> unit-test their use of the instrumentation code. For example, the
> `CollectorRegistry.get_sample_value` in Python.

**Inferred**

The maintainer's "assertions against statistics ... that are collected" describes this client's helper for tests, which reads values after the fact. The same client also raises in place, in production, on a wrong label count, wrong label names or a negative increment.

**No stated rationale found**

For raising, rather than ignoring, on a wrong label count, and for not validating label values: none in `metrics.py` or `docs/content/instrumenting/labels.md` at v0.26.0, or in the guidelines' "Labels" section. The tracker search `repo:prometheus/client_python "label count"` returned 24 results; all titles were read and none is titled as a rationale.

**Constraints**

A pull model: values are held in memory and read at scrape time, so a test reads the same state a scrape would. Metrics register with a global default registry unless given another.

**Costs and dissent**

`get_sample_value` is "inefficient" by its own docstring. `client_golang` panics where this client raises (C6).

**Unverified**

None.

### C6. Prometheus `client_golang` and `prometheus/testutil` (v1.25.0)

The official Go client's helpers for tests, and its failures in place in production. Read 2026-12-01.

**What it does**

Every helper runs after the fact, over what a collector or registry collected. The comparison and lint helpers return an `error`; two helpers panic:

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/testutil/testutil.go
> func CollectAndCompare(c prometheus.Collector, expected io.Reader, metricNames ...string) error {

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/testutil/testutil.go
> // Counter, or Untyped. In all other cases, ToFloat64 panics. ToFloat64 returns

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/testutil/testutil.go
> // gathering fails, this function panics. (This is inconsistent with the other
> // CollectAnd… functions in this package and has historical reasons. Changing
> // the function signature would be a breaking change and will therefore only
> // happen with the next major version bump.)

In production, a panicking form and an error-returning form sit side by side. `WithLabelValues` panics where `GetMetricWithLabelValues` returns an error, on a wrong label count or a label value that is not valid UTF-8. `Counter.Add` panics on a negative value:

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/counter.go
> // WithLabelValues works as GetMetricWithLabelValues, but panics where
> // GetMetricWithLabelValues would have returned an error. Not returning an
> // error allows shortcuts like

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/labels.go
> 			return fmt.Errorf("label value %q is not valid UTF-8", val)

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/counter.go
> 		panic(errors.New("counter cannot decrease in value"))

**The stated why**

The package documentation, added in commit `74a2f46` ("Add package documentation", 2018-09-04) of pull request 454 by beorn7 (`CONTRIBUTOR` today; `MAINTAINERS.md` at v0.9.0 names Björn Rabenstein maintainer "for everything else", and the pull request's other commit is signed off with that address). The passage is unchanged at v1.25.0. It calls mocks that check the `Add` or `Register` methods were "called with the expected arguments" "in general more robust and more faithful to the concept of unit tests" than checking a collected value, and allows `ToFloat64` in simple scenarios. It does not say whether such a mock's assertion runs at the call or afterwards, and `testutil.go` defines no mock:

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/testutil/testutil.go
> // own code. Rather than verifying that a prometheus.Counter's value has changed
> // as expected or that it shows up in the exposition after registration, it is
> // in general more robust and more faithful to the concept of unit tests to use
> // mock implementations of the prometheus.Counter and prometheus.Registerer
> // interfaces that simply assert that the Add or Register methods have been
> // called with the expected arguments. However, this might be overkill in simple
> // scenarios. The ToFloat64 function is provided for simple inspection of a
> // single-value metric, but it has to be used with caution.

For panicking in `WithLabelValues`, the comment above gives chained calls: "Not returning an error allows shortcuts like".

**Inferred**

As in C5, failing in place on misuse is a property of the production API, here with a twin that does not panic (`GetMetricWith…`) for a caller that wants an `error`.

**No stated rationale found**

For why `ToFloat64` panics rather than returning an `error`: none in its doc comment at v1.25.0, pull request 454 (body and review comments) or issue 58, which proposed that it return `NaN`.

**Constraints**

A pull model, as C5. A Go test fails by `t.Error`, `t.Fatal` or a panic; the helpers that return an `error` leave that choice to the test.

`WithLabelValues` returns the labelled metric, not nothing, and the chained call its comment gives as the reason uses that return. Its twin returns the metric and an `error`:

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/counter.go
> func (v *CounterVec) WithLabelValues(lvs ...string) Counter {

Source: https://github.com/prometheus/client_golang/blob/v1.25.0/prometheus/counter.go
> func (v *CounterVec) GetMetricWithLabelValues(lvs ...string) (Counter, error) {

**Costs and dissent**

`CollectAndCount` panics, which its own documentation calls "inconsistent" and keeps only to avoid a breaking change (quoted above).

**Unverified**

None.

### C7. What Rust users and Python users expect of a test fake (Rust 1.100.1; API Guidelines at `97a0969`; Python 3.14)

Primary sources on failing in tests and on mocks. Read 2026-12-01.

**What it does**

Rust. The Book: a panic fails a test, and in tests panicking is "more appropriate" than returning a `Result`; a test may also return a `Result` and fail on `Err`:

Source: https://doc.rust-lang.org/1.100.1/book/ch09-03-to-panic-or-not-to-panic.html
> If a method call fails in a test, you’d want the whole test to fail, even if
> that method isn’t the functionality under test. Because panic! is how a test
> is marked as a failure, calling unwrap or expect is exactly what should
> happen.

Source: https://doc.rust-lang.org/1.100.1/book/ch11-01-writing-tests.html
> Writing tests so that they return a Result<T, E> enables you to use the
> question mark operator in the body of tests, which can be a convenient way to
> write tests that should fail if any operation within them returns an Err
> variant.

On library code given bad values, the Book prefers an error and keeps panics for broken contracts; the API Guidelines ask that inputs be enforced:

Source: https://doc.rust-lang.org/1.100.1/book/ch09-03-to-panic-or-not-to-panic.html
> If someone calls your code and passes in values that don’t make sense, it’s
> best to return an error if you can so that the user of the library can decide
> what they want to do in that case.

Source: https://github.com/rust-lang/api-guidelines/blob/97a0969cb07fe4cabb0eed8a56234053f47d83dc/src/dependability.md
> Instead, Rust code should _enforce_ the validity of input whenever practical.

Python. `unittest.mock` fails in place on misuse when asked to (B5), and its assertions such as `assert_called_with` run after the fact.

**The stated why**

The Rust Book (the Rust project) gives its reason in the first quotation above: "Because panic! is how a test is marked as a failure". The `unittest.mock` documentation gives its reason for autospeccing in B5.

**Inferred**

None.

**No stated rationale found**

No primary source found that states what Rust users, or Python users, expect of a test fake a library supplies. Looked in the Rust Book, chapters 9.3 and 11.1 at 1.100.1; every page of the Rust API Guidelines at `97a0969`, where a search for `mock`, `fake`, `stub` and `test double` finds none; and `unittest.mock` at 3.14. No PEP on test doubles was searched for.

**Constraints**

The Book's guidance on panicking in tests concerns test code itself (`unwrap`, `expect`), not a library's test fake.

**Costs and dissent**

The Book offers two ways to fail a test, a panic or a returned `Err`, and names neither as the norm for fakes.

**Unverified**

Any claim about what users "expect" beyond these documents.

## Comparables that chose otherwise

Each of these chose not to fail in place, or not by default, where a stricter choice was open to it. Its why is given where its authors stated one.

- **OpenTelemetry's specification (C1)** swallows at run time by default, misuse included: "users would prefer to lose telemetry data rather than have the library significantly change the behavior of the instrumented application." Its strict handler names staging, not tests, and a reviewer's proposal that strict mode stop suppressing errors and name tests was deferred.
- **OpenTelemetry Rust (C2)** removed its error-handler hook in favour of internal logs, because "Internal logs support is now available". A handler is again a planned callback, not a way to fail the caller.
- **CPython's logging (B3)**, for an error a handler passes to `handleError`, prints it and carries on, "so that errors which occur while handling logging events ... do not cause the application using logging to terminate prematurely". `StreamHandler.emit` passes it every `Exception` but `RecursionError`, which it re-raises, and `Handler.handle` catches nothing itself. Its development setting prints such an error rather than raising it. Of the sites read, it raises to the caller only for a level that is not an integer and at `shutdown()`.
- **PEP 565 and Development Mode (B2)** show more in development and tests, and turn nothing into an error by default. No reason is stated for recommending `default` over `error` to test runners.
- **pytest's thread and unraisable plugins (B6)** warn by default and fail only under `-W error`, after the test phase. No pytest author states why; a third party's reason is that failing by default would break many test suites.
- **`cadence` (A1)** keeps a `send` that returns nothing, with a default handler that discards. No reason is stated for discarding rather than logging.
- **Mockito's JUnit 4 entry points (C4)** stay at `WARN`, or fail only on unused stubs, because a strict default "would have been an incompatible change". The JUnit 5 extension and the session default to `STRICT_STUBS`. Loose mocking, a separate default, is kept because it "improves the quality of tests by forcing users to be explicit about what they want to stub / verify".

## Leads that did not hold

Each research subagent was given leads from the author's memory to check. These did not hold, or held only in part:

- **mockall (A4).** The lead joined two mechanisms. `checkpoint` is an explicit method that validates and then clears expectations; the check at drop is generated in `Drop` and skipped while the thread is panicking. No stated reason for panicking was found; the only stated why found covers why `checkpoint` clears.
- **A panic in `drop` during unwinding aborts (A7).** std at 1.100.1 says it "will likely abort the program"; the API Guidelines say it "causes the program to abort".
- **RFC 2116 (A2)** holds in part. It keeps the infallible default for a stated reason; its sentence about a flag rather than changing the default concerns `oom=panic`, not `try_reserve`; and it leaves a fallible method against a fallible type undecided, and gives no reason for the `try_` prefix.
- **RFC 1937 (A9)** holds in part. Its reason is to allow `?`, it calls the `#[test]` case "only an inconvenience", and its principle that "panics are only for bugs" is stated in a goal about `main`.
- **Standard-library logging raises in development (B3).** Holds in part. With the default `raiseExceptions = True`, an error a handler passes to `handleError` is printed to standard error, not raised to the caller. Of the sites read, the flag makes logging raise only for a level that is not an integer and at `shutdown()`. A `RecursionError` in `StreamHandler.emit`, and an error from a filter or from an `emit` that does not call `handleError`, reach the caller whatever the flag. pytest's capture handler re-raises what reaches its `handleError` (B4). `logging/handlers.py` was not read.
- **PEP 565 and `-X dev` turn warnings into errors (B2).** Both only show more, with the `default` action; `-W error` stays a separate opt-in.
- **pytest's thread and unraisable plugins fail the test (B6).** By default they warn and the test passes. Under `-W error` they fail it, after the phase, not in place.
- **`spec` and `spec_set` check a call's signature (B5).** Only autospec raises `TypeError` at the call; a plain `spec` uses the signature only to match assertions.
- **A stated reason for pytest's `-W error` and `filterwarnings = error` (B1).** None found.
- **OpenTelemetry says SDKs "should" allow stricter handling that "fails fast" (C1).** The text is a MUST since pull request 757, a MAY before it. "Fail fast" appears only about initialisation. Only "staging" is named; "during tests" was a review proposal in pull request 153 that was not adopted.
- **OpenTelemetry Rust's `set_error_handler` (C2).** Removed in 0.27.0 by pull request 2260; absent at 0.33.1.
- **OpenTelemetry Python's handler as strict handling (C3).** It catches a handler's `Exception`, suppresses the original, and no SDK code path at v1.45.2 reports into it.
- **The Python Prometheus client raises on an invalid label value (C5).** It raises on a wrong label count or wrong label names, and converts every value with `str()`. The Go client checks the count and UTF-8 validity (C6).

Research 16's quotations re-checked here held: E9 (`cadence`), T2 (`tracing-mock`) and T5 (pytest pull request 7231, bluetech, `MEMBER`).

## Leads not examined

- The `try_reserve` tracking issue rust-lang/rust#48043, and whether `oom=panic` shipped (A2).
- RFC 1084 and the scoped-task trilemma, which research 16 records in D2 (A8).
- libtest's source for how an `Err` from a test is reported (A9).
- pytest issues 4942, 4943, 5282, 13021 and 13027, found by search and not read (B4, B6).
- PEP 565's resolution message on mail.python.org (B2).
- OpenTelemetry Java's and Go's error handlers (C1). The specification says Java's goes through `java.util.logging`.
- Mockito issue 792, linked from issue 769 (C4).
- A PEP on test doubles (C7).

## What "strict" could cover, case by case

The sections from here to the end were written after the first adversarial review. They report and choose nothing. Where they say a strict fake "could" do something, it is a possibility the findings leave open, not a proposal.

A strict fake could do one of two different things with a write it finds wrong:

- **Report in place, and record as today.** The write fails at the call, and the record and the counters say what they say today. The rules of statement 9a, what is accepted and what is refused, are unchanged.
- **Change the outcome.** The write is refused where production accepts it. That is statement 9a's stated opposite: "a test under a fake core could ... refuse one production would accept."

Either one fails a write, which `NeverFailsNeverBlocks` excludes as written (see "Beside the promise that a write never fails").

| Case | Today, under a fake | Known at the write? | Would failing change the outcome? |
| --- | --- | --- | --- |
| A row that does not fit | Refused, counted, recorded, logged | Yes | No: production refuses it too |
| A row that is too large | Refused, counted, recorded, logged | Yes | No: production refuses it too |
| A tenant named for a tenant-free table | Accepted, flagged, counted, logged | Yes | Only if it were refused |
| A tenant-scoped row with no tenant | Accepted, marked, counted, not logged | Yes | Only if it were refused |
| A handle whose block has ended | Discarded, counted, recorded if a run is in force | Yes, if a run is in force | No |
| A write while establish is ending | Discarded, counted, recorded | Yes, on the writing thread | No |
| No establish in force | Discarded, counted on the confluence, not recorded | There is no fake | Not applicable |
| A full queue | Cannot happen | Not applicable | Not applicable |
| A table from another confluence | No outcome (open question 24) | Not applicable | It would give one |
| A snapshot state table | Cannot be written | Not applicable | Not applicable |

### A row that does not fit

- **Today.** `RefuseInvalidRow` refuses it whole, counts it as `rejected_invalid`, records it with that outcome, and raises `FailureCounted`, so the first one for a table is logged at once (`OnsetThenTotal`).
- **In place.** The fake decides this at the write, with the row and the table in hand, so it could report there. The outcome would not change: production refuses the row too.
- **What a test gains.** The failure points at the line that wrote the row. A test that never reads the record still fails if the failure is a panic or an exception nothing catches, or a returned error the code passes up with `?` to a test that returns `Result` (A9). A returned error that the code inspects or discards fails nothing on its own (see "Exceptions and results").
- **What a test loses.** Where the failure propagates, as above, the code after the write does not run in the test, where in production it does. In Rust, the `Writing` guidance says a typed row "can rule out most misfits at compile time", so fewer misfits would be left for a strict fake to catch in Rust than in Python.

### A row that is too large

- **Today.** As a misfit, with `rejected_oversize`. Statement 9b confirmed that the maximum applies under a fake. How a row is measured is open question 21, and the maximum comes from configuration with no default (open question 16).
- **In place.** As a misfit; the outcome would not change.
- **What a test gains.** The failure at the line, for a row production would refuse at the same configured maximum. Inferred: a test configured with another maximum learns about that one, not production's.
- **What a test loses.** As a misfit. And what is flagged would move when open question 21 is decided.

### A tenant named for a tenant-free table

- **Today.** Accepted. The row stores no tenant; the write is counted in `tenant_dropped`, logged (the level is open question 33), and recorded as accepted with `tenant_dropped` true. Ticket 11 put statement 18a with the reason that "A test can then assert that no write dropped a tenant", which is the check after the fact the fake already gives.
- **In place.** It could be reported while the write is still accepted and recorded so, or refused. Refusing it changes the outcome and is 9a's stated opposite.
- **What a test gains.** A mistake production keeps quiet, a tenant silently not stored, shows at the line.
- **What a test loses.** If refused, the test's outcome differs from production's. Either way, where the failure propagates, the test stops where production carries on.

### A tenant-scoped row with no tenant

- **Today.** Accepted: "kept, marked unattributed and counted; it is never attributed to any tenant". It raises no `FailureCounted`, so it is not logged. The record gives its attribution as `unattributed`.
- **In place.** The specification treats this as a supported write, not a malformed one. Whether it is "unexpected", in the maintainer's word, depends on the application: one that means every row to carry a tenant would call it a mistake, one that writes such rows on purpose would not.
- **What a test gains.** For the first kind of application, the line that forgot the tenant.
- **What a test loses.** For the second, a strict fake that failed here could not be used for those tests at all.

### A write through a handle whose block has ended

- **Today.** `DiscardWriteThroughClosedHandle` counts it on the confluence, and records it only "if confluence.has_run".
- **In place.** Under a fake run, yes. With no run in force there is no fake to do it.
- **By language.** In Python a handle bound by a `with` statement can still be reached after the block. In Rust, if the handle were a value lent to a closure scope, the compiler could rule out a use after the block. Inferred; the specification leaves the Rust shape as "a guard or a closure scope".
- **What a test gains.** A use of a handle after its block, a bug, shows at the line.
- **What a test loses.** Under `SharedHandle`, the write may come from a thread or task the handle was passed to, and the failure lands there (see "One behaviour for both clients").

### A write while establish is ending

- **Today.** `DiscardWriteWhileClosing` counts it as `discarded_closing`, and a fake run records it.
- **When it happens under a fake.** By this file's reading of the rules (under "What the specification proposes today"), a fake run ends in the step after it begins closing, so such a write arrives between the two, which suggests another thread or task.
- **In place.** Possible, but the failure would arise on the thread that wrote, not on the one ending establish, which is typically the test's. Python prints an exception raised on another thread, and pytest reports it after the test phase as a warning, a failure only under `-W error` (B6). A panic at drop on another thread did not fail a `mockall` test (A4, issue 461).
- **What a test gains.** Little the record does not already show.
- **What a test loses.** A failure where the test may not see it.

### A write with no establish in force

- **Today.** `DiscardWriteWithoutRun` counts it on the confluence as `discarded_not_established`. No run exists, so no fake is in force and nothing is recorded. This covers a write before any establish, and one after a fake run has ended, such as from a background thread still running when a test's establish block closes.
- **In place.** A strict fake cannot fail here, because none exists. Something else would have to: the confluence or the handle, outside any run. That is beyond a fake core as the specification defines one.
- **A recorded answer.** Asked in ticket 11 (round 15) whether a host that never establishes has turned the client off or meant its writes to be recorded, the maintainer answered "Turned off". The ticket records that no rule changed because of it. This file draws nothing further from it.

### A full queue

A fake core has no queue bound, so `rejected_queue_full` cannot occur under one (statement 10a). A strict fake would have nothing to fail on unless it gained a bound. Statement 10a was confirmed after the agent answered that "the user of the client" does not see a queue-full refusal, only the host does.

### A write to a table declared against another confluence

Open question 24 asks what happens to it, and until then "this module gives it no outcome". A strict fake that failed on it would give it one, which is what the question asks. It is left to open question 24.

### A snapshot state table

It cannot be written (open questions 4 and 5), so there is nothing to fail.

## Forms of failing in place, for Rust and for Python

Each form below is named by what it would do here, then given its comparables' stated why, its costs, and its fit. A fit names which of three constraints of this client the comparable does not share:

1. **A write never fails and never blocks** (`NeverFailsNeverBlocks`).
2. **A write returns nothing.**
3. **One behaviour serves Rust and Python** (the maintainer's standing guidance in `CONTEXT.md`).

By the rule under "Citing a comparable", a comparable's stated why "justifies" only if the reason itself fits this client with no Inferred step; otherwise it "informs". This file proposes nothing, so each fit says only which of the two the reason could do.

### F1. A second call that returns its error, beside the write that returns nothing

- **Here.** The client could offer, beside today's write, a second one that returns a result in Rust and raises in Python. Under a strict fake it would report what it found. What it would return under the production core or the non-strict fake is a further question. A write there never fails at the call, but it is still refused or discarded in the cases "The outcomes of a write" lists, and today the call reports none of them.
- **Comparables and their stated why.** `cadence` (A1) added a `send` that returns nothing "so that callers aren't forced to do something perfunctory with it", a contributor's suggestion its owner relayed and accepted, beside `try_send`. RFC 2116 (A2) keeps the default infallible because "most developers aren't prepared to handle it, or interested", and adds `try_reserve` for those who are. `client_golang` (C6) keeps `WithLabelValues`, which panics, because not returning an error "allows shortcuts like" chained calls.
- **Costs.** A duplicated surface ("Fairly straight-forward, but a bunch of duplicate code", RFC 2116), and "massive disagreement" on methods against types. Through `cadence`'s `send`, a failure reaches only the handler, and the change broke callers.
- **Fit.** Each comparable offers its fallible call on its production path, where the call can really fail. Here a write never fails and returns nothing (constraints 1 and 2). Outside a strict fake it still has an outcome: it can be refused as not fitting, as too large or, under the production core, as meeting a full queue, or it can be discarded through an ended handle, while establish is ending or with no establish in force. So a fallible twin could have something to report under the production core and the non-strict fake, as well as under a strict one. Whether it would, and how that would stand beside `NeverFailsNeverBlocks`, which says "A write returns nothing", is left open here. Inferred: a twin that reported a queue-full refusal would show the caller a refusal that, in the agent's answer before statement 10a was confirmed, "shows only to the host" (ticket 11). Of the stated reasons, `cadence`'s and `client_golang`'s are for the call that returns no error, which the client already has. RFC 2116 also gives one for its fallible call, added "For users without unwinding" (A2); that reason is about handling allocation failure on the production path, not about a call used under a test fake. None of the three gives a reason for a fallible call used only in tests. **Informs.**
- **By language.** In Rust this form leaves today's write and its return type alone. In Python the twin could raise.

### F2. The same write fails in place under a strict fake

- **Here.** In Python the write could raise under a strict fake, with no change to its signature. In Rust the same call returns nothing (constraint 2), so failing through it could only be a panic, or a change of its return type under every core.
- **Comparables and their stated why.**
  - pytest's capture handler (B4) re-raises where production prints and carries on: "For regular programs this behavior makes sense, a bad log message shouldn't take down the program. But during tests, it is better not to skip over such mistakes, but propagate them to the user" (bluetech, `MEMBER`, the pull request's author).
  - autospec (B5): without it "your tests can all pass even though your code is broken", and with it mocks "fail in the same way as your production code".
  - Mockito's `STRICT_STUBS` (C4): "making the test fail fast and improve debuggability / productivity" (mockitoguy, `MEMBER`). Its proposed stricter level, in issue 1097, would fail at once only on an unstubbed call to a method that returns a value, and leave calls to `void` methods to verification afterwards, as "a design choice to drive clarity and understanding of ASK vs TELL style interactions". A commenter disputed that: "`void` methods are usually expected to have some side-effect".
  - In Rust, `tracing-mock` (A3) and `mockall` (A4) panic in place; no stated reason was found for either. The Rust Book (C7): "Because panic! is how a test is marked as a failure", said of test code.
- **Costs.** pytest's change broke tests that log bad records on purpose, and its maintainers kept it (B4). Mockito's check is a heuristic with false positives, and its defaults differ by entry point (C4). Autospec runs code while introspecting and rejects real instance attributes (B5). Application code that catches broad exceptions could absorb the failure (C4, Inferred; a commenter's proposal in issue 1097 to check afterwards as well). In Rust a panic at drop during unwinding will likely abort (A7). A Rust panic that crosses PyO3 becomes `PanicException`, a `BaseException`, so that panics "are not accidentally caught"; tests then match on `BaseException` (A10).
- **Fit, Python.** pytest's reason comes closest: a tool for tests that departs on purpose from a production path that swallows the same mistake, giving a reason about tests. Its changelog gives the cost it removed: the mistake's output "is not displayed by default for passing tests", so the mistake was invisible. Under the non-strict fake a misfit is not invisible: it is recorded with its outcome and counted, and a test can assert on the record, which `FakeCoreRecordsWrite` gives every write not accepted, with its outcome. Reading the record's quiet entry as the skipping-over pytest names is this file's step, not pytest's. Nor does pytest share constraint 3: it is Python only. Mockito's own proposal for failing at once leaves out calls that return nothing, which a write here is, for a reason of API clarity; that reason concerns its stubbing and verification API, which this client does not have. Autospec's stated reason is fidelity to production: with it, mocks "fail in the same way as your production code" (B5), whose counterpart is a real object that raises on misuse itself. Here production never fails at the call (constraint 1), so a strict fake would not fail in the same way as production. Mockito's `STRICT_STUBS` does not rest on that reason. It fails when code under test calls a stubbed method with arguments other than those the test stubbed (C4), a mismatch with the test's own stubbing that the real method may accept: its javadoc lists intentional use of a different argument among the cases it flags. Its stated reason, "making the test fail fast and improve debuggability / productivity" (C4), is about tests alone, as a strict fake's would be. But it checks calls against what the test stubbed, where a strict fake would check writes against the client's rules, and Mockito is Java only (constraint 3). Inferred: whether its reason carries over from a mock's stubbing to a fake's rules is this file's step, not Mockito's. **Informs**, for the Python client and for both.
- **Fit, Rust.** A panic: the Book's reason is about test code, not a library's fake (C7's constraint). Decision 0004 rejects `panic!` outside test code, and a fake the client ships is in the library (this file's reading, under "Repository constraints"). The maintainer's reluctance to panic is a leaning about this, not a decision. `tracing-mock` and `mockall` state no reason. **Informs.** A changed return type: every caller of every write would then hold a result under every core. Under the production core and the non-strict fake, that result could carry the outcome the write already has, or always be success. Which one is not decided here, and either way the change contradicts "A write returns nothing" in `NeverFailsNeverBlocks` as written. Inferred: Rust would warn on each one ignored, which is the warning `cadence` issue 65 opened to spare its callers. **Informs.**

### F3. A switch at build time

- **Here.** The Rust client could compile a strict check in or out with a Cargo feature or a `cfg`.
- **Comparables and their stated why.** `debug_assert!` (A5) is "useful for checks that are too expensive to be present in a release build". The Cargo book (A6) gives no reason for the form; its reason that features "should be *additive*", and its advice that where behaviour must differ, "use runtime options to control which is used", are constraints on it.
- **Costs.** Inferred (A6): Cargo builds a dependency once with the union of its dependents' features, so once one dependent turns on a strictness feature, every crate in the build gets it. PyO3's maintainers declined a feature that changed behaviour, because a feature has "limited discoverability and debuggability" (A10). Inferred and unverified (A5): `cfg(test)` is set only for the crate under test, so the client's own `cfg(test)` code would not be compiled into an application's tests.
- **Fit.** Python code has no Cargo switch of its own, but the Python client is a native extension that maturin builds from the Rust client (`crates/transectpy/Cargo.toml`, `crates/transectpy/pyproject.toml`), so a switch in the core could be set when a wheel is built and reach Python too. Inferred: a Python test could not then turn it on or off. It would come with whichever build of the extension is installed, chosen by whoever built that wheel, where a Rust application chooses it in its own build. So the two clients would differ in how strictness is chosen (constraint 3), though not necessarily in what a strict check does. A feature that makes writes fail is not additive, which is what the Cargo book's stated reason argues against. **Informs.**

### F4. A configurable error handler

- **Here.** A fake, or the client, could take a handler called with each refused write, and a test could supply one that records or fails.
- **Comparables and their stated why.** OpenTelemetry (C1): "Application developers may want to run with strict error handling in a staging environment to catch invalid uses of the API, or malformed config." Its default: "users would prefer to lose telemetry data rather than have the library significantly change the behavior of the instrumented application."
- **Costs.** OpenTelemetry Rust's handler was process-global and was removed (C2). OpenTelemetry Python's catches a handler's own exception and suppresses the original (C3). A handler that returns nothing can fail its caller only by panicking in Rust or raising in Python, and only where it runs on the caller's thread (C2).
- **Fit.** OpenTelemetry shares constraint 1 on its serving path only as defaults. Its implementations "MUST NOT throw unhandled exceptions at runtime", with a configured handler "the only exception" (C1), and its library "should not block end user application by default", while shutdown and an explicit flush could block (C1). Inferred: neither is as unconditional as `NeverFailsNeverBlocks`. `cadence`'s `send` also never fails at the call and hands its error to the handler (A1); whether it blocks was not checked. OpenTelemetry gives a stated reason for strictness. It does not share the rest: it names staging, not tests; it does not say an error may reach the call that caused it; and its implementations route errors to logs. In Rust a handler that must fail the caller can only panic (constraint 2). **Informs.**
- **A channel the client already has.** Under a fake, a misfit, an oversize row and a dropped tenant each raise `FailureCounted`, so they reach the host's logs through `StandardFacade`. A closed handle, a write while closing and an unattributed row do not. No comparable surveyed turns a logged record into an exception by level: Python's `"error"` filter acts on the `warnings` module (B1), and pytest re-raises only an error that reaches its capture handler's `handleError` (B4). In Rust a test subscriber that panics on an unexpected event exists (A3); whether the client logs through `tracing` is open question 31. And `OnsetThenTotal` logs only the first of a kind for a table at once, so a test that escalated log records would see the first refusal per table, not each.

### F5. Assertions after the fact over the record

- **Here.** This is what the fake offers today (`FakeCoreRecords`). A helper could check the record when the test chooses, and fail with a message. In Rust it could return a result the test passes on with `?` (A9), or panic in test code (C7); in Python it could raise.
- **Comparables and their stated why.** Mockito's design note for strict mocks leaves calls to `void` methods to verification after the fact, for the reason quoted under F2 (C4). `get_sample_value` is "intended only for use in unittests", a purpose, not a reason (C5); the Prometheus guidelines say client libraries are "ENCOURAGED to offer ways that make it easy for users to unit-test their use of the instrumentation code". The Rust API Guidelines, of destructors: "provide a separate method for checking for clean teardown, e.g. a `close` method, that returns a `Result`" (A7).
- **Costs.** It is not in place: the failure points at the assertion, not the write, and a test that forgets the check passes. `mockall` also checks call counts at drop, which runs without the test calling anything, and its authors give no reason for checking there (A4). Inferred: such a check would catch a test that forgets an explicit one. A user reports that it fired before a test's own `Err` (A4, issue 671).
- **Fit.** It shares all three constraints: the write is untouched, and the check is the same in both clients. The Book's reason reaches the test's own code, its `unwrap`, `expect` or `?` on a result a helper returns; a helper the client ships is library code, which C7's constraint and decision 0004 (this file's reading) leave outside it. `client_golang` has the contrary case: `CollectAndCount` panics, and its own documentation calls that "inconsistent" with the helpers that return an `error` (C6). What this form does not give is what the maintainer asked for, a failure in place. **Informs.**

### F6. A report at the end of a scope

- **Here.** At the end of the establish block a strict fake could report what the run refused. In Python, `__exit__` can raise. In Rust a guard's `Drop` returns nothing, so it could only panic or leave a record; a closure scope could return a result (A8).
- **What the promise covers.** `NeverFailsNeverBlocks` names opening a handle, closing one and writing. Ending establish is not among them; its surface's `LoudFailure` covers a refused establish. The end of a handle's block, closing a handle, is among them.
- **Comparables and their stated why.** The API Guidelines: "Instead of failing in a destructor, provide a separate method" (A7). RFC 3151 brought a closure-based design into the standard library, which it gives as the fix for the guard-based scoped threads removed before 1.0: closures, not guards, "to ensure spawned threads get automatically joined" (A8). That its scope propagates a child's panic, the RFC records under prior art as a difference between Crossbeam's old and new designs: "In the old design, panics were silently ignored" (A8). That describes the change and states no reason for it. The reason the RFC does state, for not returning a `Result` of the panics instead, is that this "quickly gets complicated" (A8). Mockito's check at the end of the session cannot be absorbed by code under test (C4, Inferred).
- **Costs.** A panic in `drop` during unwinding will likely abort, and destructors do not run on some exits (A7). The `Establishing` guidance allows a guard or a closure in Rust, and only the closure can return a value.
- **Fit.** It shares constraints 1 and 2: writes are untouched. Constraint 3 holds only if Rust's establish is a closure scope or has an explicit method; a guard alone cannot return. **Informs.**

## One behaviour for both clients

- **One rule, two expressions.** `AGENTS.md` puts behaviour in the core and has the clients translate it. A strict check could be decided once in the core, with Python raising and Rust returning an error from some call (F1, F5 or F6). Whether that meets the standing guidance, "One behaviour for Rust and Python", is the maintainer's to say.
- **Through today's write.** Python can raise through it with no change. Rust cannot without a panic or a changed return type (F2).
- **Typed rows.** A typed row in Rust rules out most misfits at compile time, so a strict fake would catch fewer in Rust than in Python, even under the same rules.
- **Exceptions and results.** A Python exception travels up until caught. A Rust error is ignored unless the caller uses it.
- **The end of a scope.** Python's `__exit__` can raise. A Rust guard's `Drop` cannot return a value; a closure scope can (A7, A8).
- **Threads and tasks.** In Python an exception on another thread goes to `threading.excepthook`, which prints it, and pytest reports it after the test phase as a warning (B6). In Rust an error on another thread is seen only by code on that thread, and a panic there is lost unless the thread is joined; `std::thread::scope` joins and propagates it (A8), and a `mockall` check that fired on another thread did not fail the test (A4). Open question 27 asks whether one handle may be used from several threads or tasks at once; until it is decided, a handle may be.
- **Across PyO3.** A Rust panic in the core reaches Python as `PanicException`, a `BaseException`, not the `Exception` a Python strict fake would most likely raise (A10).
- **What users of each expect.** No primary source was found that states what Rust users, or Python users, expect of a test fake a library supplies (C7). Anything said here about their expectations would be Unverified.

## Beside the promise that a write never fails

- **As written.** `NeverFailsNeverBlocks`: "Opening a handle, closing one and writing never fail and never block, whatever the state of the confluence, the run, the queue or the data writer." It has no exception for a fake run. A strict fake that fails a write in place contradicts it as written, and would need an exception written into it. The ticket describes the promise as one made for the serving path; the specification's text does not say so.
- **For tests only?** Nothing in the specification confines a fake core to tests. `HostEstablishes`, the one event a fake core is established through since ticket 25, is on the `Establishing` surface, facing the host; only reading the record, `FakeCoreRecords`, faces test code. So a strict fake would be for tests by intent and by name, not by any rule, unless the client enforced it some other way. Inferred and unverified (A5): a `cfg(test)` in the client would not do it, because the client is not the crate under test when an application's tests build it.
- **Where a test could differ from production.**
  - **Application code catching the failure.** In Python, `except Exception` around a block would absorb the failure, and the test would run that branch, which production never takes because there the write never raised (C4, Inferred).
  - **Control flow cut short.** Where the failure propagates, as a panic, an exception nothing catches or an error passed up with `?`, the lines after a failed write do not run in the test; in production they do, so code after such a write cannot be tested under a strict fake. A returned error that the code inspects or discards cuts nothing short.
  - **A failure on a thread other than the test's.** It arrives late or not at all (B6, A4). The test can pass while the strict check found something.
  - **A dropped tenant.** Production accepts the write. A strict fake that fails on it can fail a test where production runs through, and one that refuses it records an outcome production never has, which is 9a's stated opposite.
  - **A test that passes.** If no strict check fires on the paths a test runs, a strict fake adds no difference from production of its own on those paths. The differences the fake core already has remain. No write under it is refused as queue-full ("A fake core has no queue bound, so this never happens there", `RefuseRowWhenQueueFull`; statement 10a), and an accepted row is given no position and is neither queued nor stored (statements 16b and 16c). So a test whose writes are all valid could pass under a strict fake, as under the non-strict one, while production refuses some of them as queue-full. The differences above, which a strict fake would add, arise only on paths where it fails.

## One fake with a strict option, or two fakes

Neither is chosen here.

- **One fake with an option.**
  - *Comparables.* Mockito's `Strictness`, one setting chosen per test class, session, mock or stubbing (C4); OpenTelemetry's handler, whose registration its specification leaves to "language-specific conventions": a package-level setter in Go's illustration and a filter on one component in Java's (C1). OpenTelemetry Rust's handler was process-global (C2) and Python's handlers are process-wide (C3); `logging.raiseExceptions`, one process-global flag that pytest reads (B3, B4).
  - *Costs.* Mockito's defaults differ by entry point and drew objections, and its planned strict default for JUnit 4 never arrived. A process-global option reaches every test in the process. Inferred: an option given at establish would be local to one run.
  - *Beside the confirmed statements.* 9a to 18b describe one fake. With an option, those about rules (9a, 9b), the absence of a queue bound and storage (10a, 10b), what is counted and recorded (16a to 17) and the dropped-tenant flag (18a, 18b) could hold in both modes, if the strict mode reports in addition to recording. What it would change is `NeverFailsNeverBlocks` for writes. In ticket 11, round 15, the agent put its reading that statement 9a stands for the fake "which never fails a write and records each write with its outcome", inviting a correction under Other; the maintainer chose "Follow-up ticket" and gave none. No statement put covered a strict mode.
- **Two fakes.**
  - *Comparables.* `Mock` and `create_autospec`, two constructors (B5). The maintainer's words, "two different fakes". `cadence`'s `send` and `try_send` are two calls, not two fakes (A1).
  - *Costs.* Inferred: if the specification modelled the second fake as a kind of core of its own, `CoreKind` would gain a value, and each rule that requires `core = fake` would have to say which fake. Nothing read here makes that modelling necessary, and this file does not weigh others. The maintainer's aside in ticket 11, round 3, was plural: for "many fakes, and definitely any fakes that we would provide to the user of the client, these decisions that we have confirmed are probably correct". That is a leaning, and it reaches a second fake given to users. The scope question put after it, and answered "Yes, they stand", named only the one user-facing fake the specification describes. Whether each statement holds for a second fake has not been put. Two surfaces to document, test and keep in step.

## What the findings bear on

This section reports. It decides nothing.

- **`NeverFailsNeverBlocks`.** As written it has no exception for a fake run. A strict fake that fails a write in place would need one. The specification is not edited here.
- **The maintainer's reluctance to panic in Rust** is a leaning about a strict fake, not a decision. Beside it, as facts: decision 0004 rejects `panic!` outside test code, for product code; a Rust panic crossing PyO3 becomes a `BaseException` (A10); `tracing-mock` and `mockall` panic with no reason found (A3, A4); and the Rust Book's reason for panicking concerns test code itself (C7).
- **The Prometheus comparison, checked.** Tests of both official clients read collected values after the fact (C5, C6), which matches the non-strict fake as the maintainer described it. Neither client has a strict mode for tests. Their failures in place, Python's `ValueError` on a wrong label count or wrong label names and Go's panic in `WithLabelValues`, are production behaviour, the same in tests as in production; a write here never fails, so it has no such behaviour to share. The comparison therefore gives no precedent for a strict fake. `client_golang`'s documentation also prefers mocks that check calls over reading values (C6).
- **Open questions, named and not resolved.** 16 and 21, the maximum row size and how a row is measured, which fix what an oversize check would flag. 23, a fake core on an inherited confluence, which a strict fake would meet as the fake does. 24, a write to a table from another confluence, to which a strict fake that failed would give an outcome. 27, a handle shared across threads or tasks, which decides where a failure could land. 31, the Rust logging crate, which bears on whether a test subscriber could escalate the client's log records. 33, the level of a dropped tenant's record.
