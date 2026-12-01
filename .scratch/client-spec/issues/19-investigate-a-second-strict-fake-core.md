# 19: Investigate a second, strict fake core

**What to build:** The maintainer can decide whether the client offers a second fake core that is strict, beside the one the specification describes today, and how such a fake would look in the Rust client and in the Python client. This ticket delivers findings and the options they leave. It chooses none of them, resolves no open question, does not edit the specification and adds no code.

The maintainer raised this on 2026-11-25, while confirming in ticket 11 that the fake core applies the same declaration, row and tenant rules as the production core. Their words, verbatim, from ticket 11's hand-back (round 14, statement 9a):

> Overal I think option 1, So that it provides users a way to experience a production-like experience and the ability to test more easily. Kind of similar to Prometheus client, where you can do assertions against statistics or something that are collected.
> That said, I think that there is value in maybe providing two different fakes. One that is more production-like in that it never raises, never causes trouble for the consumer and only collects statistics and other information that we talked about. But then on the other hand, I think that there should also be another fake that is very strict. Provided improperly formatted data or something that's unexpected, it will raise an error in place. It will return an error in place. This might be weirder or more tricky for the Rust client, given the requirements around return types and errors, and given that we don't want to do a panic or anything like that. But for the Python client, it would be easier. Something to consider and investigate further. I would probably investigate this further in a follow-up ticket. That said, it sounds like the more production-like, non-strict fake can go ahead and be confirmed.

Option 1 was "It stands": the confirmation of the fake core the specification describes. Asked how the strict fake should be carried, the maintainer chose "Follow-up ticket" over a new open question in the specification. This is that ticket. Nothing about a strict fake is decided, and the specification says nothing of one.

What the specification proposes today. Check each against `docs/specs/transect-client.allium` before relying on it, since this list may be stale:

- **One fake core.** A test establishes a fake core on a confluence (`EstablishFakeCore`). It applies the same declaration, row and tenant rules as the production core, the maximum row size included. It has no location, no data writer, no local databases and no queue bound.
- **It records, and nothing fails.** A fake core records every write made while it is in force, with its outcome (`FakeCoreRecordsWrite`, `RecordedWrite`, the surface `FakeCoreRecords`). Under a fake core, which has no queue bound, a write's outcome is one of: accepted, refused as invalid or as oversize, or discarded because establish was closing or the handle's block had ended (`WriteOutcome`). Each recorded write also says whether it dropped a tenant.
- **A write never fails, never blocks and returns nothing**, under a fake core as in production. A test learns what happened by reading the record and the counters afterwards.

What to investigate:

- **What "strict" would cover.** The maintainer named "improperly formatted data or something that's unexpected". List each outcome a write can have today and each thing the record flags, and report for each whether a strict fake could fail on it in place and what a test would gain or lose: a row that does not fit its table, a row that is too large, a tenant named for a tenant-free table, a write through a handle whose block has ended, a write while establish is ending, and a write with no establish in force.
- **How failing in place could be expressed in each language.** In Python a strict fake could raise. In Rust a write returns nothing today, and the maintainer does not want a panic. Report the forms other libraries use, each with its stated why and its costs, and what each would do to the client's API: for example a second method that returns a result beside the one that returns nothing, a strict fake that returns an error through the same call, or assertions run over the record after the fact. These are examples to examine, not a list to choose from.
- **One behaviour for both clients.** The standing guidance is one behaviour for Rust and Python. Report whether a strict fake can be the same in both, and what differs if it cannot.
- **Its relation to what is settled.** A write never fails and never blocks. Say plainly how a fake that fails in place stands beside that promise, which is made for the serving path: whether it is an exception for tests only, and whether a test written against a strict fake could then pass or fail differently from production.
- **One fake with a strict option, or two fakes.** The maintainer spoke of "two different fakes". Report what each form costs, including how each would sit with the confirmed statements about the fake core, and choose neither.

Where to start, and what it does not cover:

- `research/16-client-shape-and-failure-posture.md`, sections T1 to T10 and stated behaviour 5, surveys ten test fakes. None promises to apply the real backend's rules, and three depart from production on purpose. pytest raises on a log record that fails to format, where production prints and carries on, and its maintainer gave the reason: "during tests, it is better not to skip over such mistakes, but propagate them to the user." `tracing-mock` panics on a mismatch. Section E9 records `cadence`, which keeps a `try_send` that returns a `Result` beside a `send` that returns nothing.
- That file did not ask the question this ticket asks. For each fake it records whether it shows drops and where it departs from production, which is where the examples above come from. It did not compare the forms a report in place can take in Rust and in Python, weigh their costs for this client, or compare what Rust users and Python users expect of a test fake. The maintainer's comparison with the Prometheus client's assertions on collected values has not been checked.
- The maintainer's aside in ticket 11 (round 3) bears on this: the confirmed statements are "probably correct" for "any fakes that we would provide to the user of the client", and "more nuanced and situational" for the client's own internal tests. This ticket is about a fake given to the client's users.

Related open questions, by number and gist. Do not resolve them:

- 23: whether a fake core may be established on a confluence a forked child inherited.
- 24: what happens to a write that names a table declared against a different confluence from its handle's.

**Research file:** `research/19-a-second-strict-fake-core.md`, created by the agent that works this ticket. `CONTEXT.md` does not list it in its table of research files, because this ticket was written after that table: raise that with the maintainer and do not edit `CONTEXT.md`. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: before any fit verdict or option is written; and before hand-back. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the library's own authors?
2. Does the file report options and their costs, or does it choose one, sketch an API as if adopted, or imply that a strict fake has been decided?
3. Does each fit argument say which constraint this client does not share: that a write never fails and never blocks, that a write returns nothing, and that one behaviour serves Rust and Python?
4. Is the maintainer's reluctance to panic in Rust, or their comparison with the Prometheus client, used as a decision or a checked fact when it is neither?

**External precondition:** Web research must be authorised for this ticket before it starts.

**Blocked by:** ticket 11, which confirms the statements about the fake core the specification describes today.

**Status:** handed back on 2026-11-30: findings and options in the research file, none chosen; pushed and opened as pull request #16 at the maintainer's request

- [x] Each outcome a write can have, and each thing the record flags, is reported with what a strict fake could do with it in place and what a test would gain or lose
- [x] The forms other libraries use for a test fake that fails in place are reported for Rust and for Python, each with its authors' stated why, its costs and its fit, or with "No stated rationale found"
- [x] The file says how a strict fake stands beside the promise that a write never fails and never blocks, and whether it can be one behaviour for both clients
- [x] The file reports options and chooses none; the specification is not edited, and no open question is resolved
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added

## Hand-back

The work is in `research/19-a-second-strict-fake-core.md`, beside the issues folder. This section summarises it. The specification is not edited, no open question is resolved, no code is added, and nothing about a strict fake is decided.

### Findings and options

The file has three parts.

- **What the specification proposes today**, as facts with line numbers: the fake core, the outcomes of a write in the order the rules take them, the promises a strict fake would sit beside, what ticket 11 confirmed about the fake, and the repository's lint policy.
- **A survey by form**, 23 systems in three groups, each with the fields under "Citing a comparable": Rust forms (A1 to A10), Python forms (B1 to B6), and strict options with the Prometheus comparison (C1 to C7), then those that chose otherwise and the leads that did not hold.
- **The analysis**, which reports and chooses nothing:
  - *Case by case.* For each outcome and flag, whether a strict fake could fail on it in place and what a test gains and loses, separating a report in place, which leaves statement 9a's rules as they are, from a changed outcome, which is 9a's stated opposite. Under a fake there is nothing to fail for a full queue, a snapshot state table, or a write with no establish in force, where no fake exists. A write to a table from another confluence has no outcome until open question 24 is decided.
  - *Six forms*, each with its comparables' stated why, its costs and its fit: a second call that returns its error (F1); the same write failing in place (F2); a switch at build time (F3); a configurable error handler (F4); assertions after the fact over the record (F5); a report at the end of a scope (F6). Every fit verdict is "informs".
  - *One behaviour for both clients.* Python can raise through today's write; Rust cannot without a panic or a changed return type. Typed rows, exceptions against results, the end of a scope, threads and tasks, and PyO3's panic handling each differ. No primary source states what either set of users expects of a library's test fake.
  - *Beside `NeverFailsNeverBlocks`.* As written it has no exception for a fake run, and nothing in the specification confines a fake core to tests. The file lists how a test could pass or fail differently from production.
  - *One fake with an option, or two fakes*, with the costs of each and how each sits with ticket 11's confirmed statements. Neither is chosen.
  - *What the findings bear on.* The reluctance to panic is reported as a leaning. The Prometheus comparison, checked: both official clients' tests read collected values after the fact, which matches the non-strict fake; neither has a strict mode for tests; their failures in place are production behaviour, so the comparison gives no precedent for a strict fake.

Every blockquote, 261 from 135 distinct links, was checked by machine as a substring of the saved text of the source its `Source:` line cites.

### Adversarial review

- **Reviewers.** Every review ran on Codex (codex-cli 0.172.0) with `gpt-6-astra`, the model `REVIEW.md` prefers, at Codex's default reasoning effort, `medium`, in a read-only sandbox with live web search. Each session header recorded the model. The author ran on Claude Opus 5.5, so the reviewers ran on the other tool, as `REVIEW.md` prefers.
- **Preflight.** Before the survey, a Codex session confirmed `gpt-6-astra` in its header and quoted from two URLs, a pinned raw file and a documentation page.
- **Triage.** Every finding was triaged by a fresh Claude Code subagent on Claude Opus 5.5 (`claude-opus-5-5`), one per lens in the first round and one for both lenses in each later round, none of them the author or a reviewer. The triagers read the web under the ticket's authorisation, read-only, and three of them ran local Python interpreters to observe the warnings and logging behaviour the file reports, which the file labels as observed and not at the tag. The author applied each triager's text, fetched each new source again into a manifest, and re-ran the quotation checks after every round.
- **Rounds.** Two at each key moment: the first at `c40b9df` and `3d985b6`, before any fit or option was written; the second at `2db6540` and `a9957de`. The fixes from the last round, applied in `900729c`, were not reviewed again.
- **Before the second key moment**, the author's advisor, a reviewer model that sees the whole session, read the analysis at `f598dde`. On its advice two fit verdicts that said a stated reason "could justify" became "informs" (F2, F5), the maintainer's round-3 aside was cited as a leaning that reaches a second fake, and round 15's reading of statement 9a was cited. These changes are in `2db6540`, which the second key moment reviewed.
- **Files.** The review, triage and survey files are under `ai_tmp/client-spec-review/19/` and `ai_tmp/client-spec-research/19/`, which are not committed.
- **Coverage, from each review's own table.**
  - *Sources lens.* In every round the reviewer's per-section count of links opened equals the file's distinct links in that section at the commit it reviewed, counted by the author at each of `c40b9df`, `3d985b6`, `2db6540` and `a9957de`. The exception is C7 in the second and fourth rounds: the two Rust Book pages did not load for it, and it checked their quotations against the Book's Markdown at the commit Rust 1.100.1 pins.
  - *Reasoning lens.* Lighter: one to four links per section in the first round, and zero to seven in each later round, chosen for the passages it reviewed. In the second key moment some GitHub API calls were rate-limited; the triagers re-checked those threads' quotations and speakers against the saved text and found no mismatch.

**Every finding, 33 in all, and the suspicions.** All 33 findings were judged valid, in whole or in part: 15 in the first round, then 7, 7 and 4. Of the suspicions, five were judged invalid, some valid in part, and the rest found no defect. None was out of scope.

| Moment, round, lens | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1, 1, sources | 1 | C6 turns "assert that methods have been called" into a failure time | Valid in part | C6, the forms table and "chose otherwise" now say the documentation does not say when a mock fails |
| 1, 1, sources | 2 | B1 omits that a filter change clears the warnings registry | Valid | B1 quotes the version check in both implementations |
| 1, 1, sources | 3 | C4 attributes a user's comment to a contributor | Valid | Comment 424744236 attributed to Druckles, `NONE` |
| 1, 1, sources | 4 | C4 says no Mockito source discusses an absorbed exception | Valid in part | Issue 1097's commenter cited, as a proposal; the Inferred label kept |
| 1, 1, sources | 5 | C4 omits the authors' reason for staying loose | Valid | Javadoc and issue 1097 quoted |
| 1, 1, sources | 6 | A10 left issue 3519 unopened | Valid | Exporting per extension, the maintainers' reasons, and the v0.30.1 source added |
| 1, 1, sources | 7 | The forms table says `WithLabelValues` returns nothing | Valid | Row reworded |
| 1, 1, sources | S1 to S3 | PyO3 at v0.30.1; warnings not run at the tag; manifests not audited | Valid in part, or no defect | Answered by 6; Unverified lines added |
| 1, 1, reasoning | 1 | C1 states no-throw without the handler exception | Valid in part | C1's Inferred and Constraints carry "the only exception" |
| 1, 1, reasoning | 2 | C6: what to assert turned into when | Valid | As sources 1 |
| 1, 1, reasoning | 3 | The forms table's Go row | Valid | As sources 7; C6 quotes both signatures |
| 1, 1, reasoning | 4 | A4: a panic is the only channel left | Valid in part | Narrowed to reporting at the call |
| 1, 1, reasoning | 5 | B1: a shown warning never raises later | Valid | As sources 2 |
| 1, 1, reasoning | 6 | B5 cuts off autospec's caveats | Valid | Code execution, instance attributes and `None` members quoted |
| 1, 1, reasoning | 7 | C4 overstates mismatch detection | Valid | Conditions stated and quoted |
| 1, 1, reasoning | 8 | B3 overstates `raiseExceptions` | Valid | Scoped to `handleError` |
| 1, 1, reasoning | S1 | C2: does a panic in the handler reach the caller? | Valid in part | Span end on the caller's thread, the metric reader in a spawned task |
| 1, 1, reasoning | S2 to S4 | Pull request 153's history; ticket 11's account; quotations and absences | Invalid | Each checked and found right |
| 1, 2, both | 1 | B1 extends the Python fallback's `once` to the C implementation | Valid | The two implementations separated |
| 1, 2, both | 2 | C4 omits issue 1097's non-void scope, its reason and the dissent | Valid | All three quoted |
| 1, 2, sources | 3 | The closing logging summaries are broader than B3 | Valid | Both summaries and B4's opening line rescoped |
| 1, 2, reasoning | 3 | C1: "only worked example" and "SDK-wide" | Valid | The language-specific clause and the Java example quoted |
| 1, 2, reasoning | 4 | The forms table credits A6 with a reason for the form | Valid | A6 recorded as a constraint on it |
| 1, 2, sources | S1 | A10's PyPI claim not cited | Valid in part | PyPI's listing cited |
| 1, 2, sources | S2 | C7's rendered Book pages | Invalid | Byte-identical to the saved copies |
| 2, 1, both | 1 | The option comparison calls OpenTelemetry's handler SDK-wide | Valid | C1's qualification and C2's and C3's scopes carried over |
| 2, 1, sources | 2 | F5 gives `mockall`'s check at drop a reason A4 found none for | Valid | Labelled Inferred |
| 2, 1, both | 3 | F2 gives Mockito autospec's reason, fidelity to production | Valid | F2 separates them; C4 quotes the "Intentional use" case |
| 2, 1, reasoning | 1 | F1 and F2 treat "returns nothing" as "nothing to report" | Valid | A write's outcome stated; a twin's contract left open; RFC 2116's reason for the fallible call added |
| 2, 1, reasoning | 3 | A passing strict-fake test "behaves alike" with production | Valid | Narrowed; the fake core's existing differences named |
| 2, 1, reasoning | S1 | F4 says OpenTelemetry promises never to block | Valid in part | C1 quotes `performance.md`; F4 says it shares the promise only as defaults |
| 2, 1, reasoning | S2 | Thread quotations unchecked after rate limits | Invalid | Re-fetched; all quotations and speakers match |
| 2, 1, both | other suspicions | Audit totals, speakers, absences, decisions | No defect | Re-checked against the saved text |
| 2, 2, sources | 1 | F6 runs RFC 3151's history together with Crossbeam's | Valid | Separated; the prior-art quote labelled |
| 2, 2, reasoning | 1 | A failure in place treated as always stopping the test | Valid | Five places made conditional on the failure propagating |
| 2, 2, reasoning | 2 | F3: "Python has no such switch" | Valid in part | The maturin-built binding named; the clients would differ in who chooses |
| 2, 2, reasoning | 3 | Two fakes: the `CoreKind` cost stated as certain | Valid | Made conditional, labelled Inferred |
| 2, 2, both | suspicions | Rate-limited threads, Book pages, audit totals | No mismatch | Re-checked |

### Open points

- **Two tables did not name this ticket.** `CONTEXT.md`'s table of research files did not list `research/19-a-second-strict-fake-core.md`, and `REVIEW.md`'s table of lenses did not name ticket 19; both were written before it. The ticket says not to edit `CONTEXT.md`. Both were put to the maintainer after the hand-back, who chose to add both on this branch (see "The maintainer's answers"). Closed.
- **What the file leaves to the maintainer.** It says, and does not answer: whether one rule decided in the core and expressed differently by each client meets "One behaviour for Rust and Python"; whether `NeverFailsNeverBlocks` would take an exception for a strict fake; one fake with an option or two fakes; and whether ticket 11's statements hold for a second fake, which has not been put.
- **The survey reports exist only as returned text.** Each research subagent's write of its report file was refused by the harness, which asks subagents to return findings as text. The author condensed the returned text into the research file. The sources and manifests they saved are under `ai_tmp/client-spec-research/19/`, which is not committed.
- **Review depth.** The reviewers ran at Codex's default effort, `medium`, and the reasoning lens opened fewer links than the sources lens (see "Coverage").
- **The last round was not reviewed after it was applied.** The fixes in `900729c` passed the quotation checks and were read by the author; no reviewer saw them.
- **Unverified items** stay marked in the research file, each with where was looked. Examples: that each PyO3 extension has its own `PanicException` type object at v0.30.1 (Inferred from the code); that a library's `cfg(test)` does not reach an application's tests; who wrote several passages, such as `cadence`'s crate documentation and the RFC 3151 text; and what a plain Mockito `mock()` checks. The CPython behaviours were observed by triagers on a local CPython 3.14.8 and on a conda-forge build of 3.14.10, and the claims rest on the pinned source.
- **Read dates.** The sources were read on 2026-12-01 (UTC), which was 2026-11-30 in the maintainer's local time. The research subagents' reports gave the local date as UTC for two of the three groups; the file gives the UTC date from the manifests.

### Gates and files

- **Baseline**, at `b77d445`, with its log outside the worktree:

  > All checks passed and the worktree is unchanged.

- **`just check-docs`** passed after the draft and after every round of fixes.
- **Quotations.** After every round, every blockquote was checked by machine against the saved text of the source its `Source:` line cites (261 at the end, from 135 distinct links), and every quoted phrase in the prose against the saved text and the repository files cited.
- **`/code-review`** (low, on `main...HEAD`) reported nothing: the diff holds only Markdown, with no code for it to check.
- **Final**, at `2adf503`, the research file and this hand-back as reviewed and fixed. The commit that records this line changes only the line itself.

  > All checks passed and the worktree is unchanged.

- **Changed files:** at hand-back, `git diff main...HEAD --stat` showed only this ticket and its research file. After the maintainer's answers it also shows one row added to `CONTEXT.md` and one changed in `REVIEW.md`, at their choice. The specification and the other tickets are unchanged. No code was added. At the maintainer's request the branch was then pushed and opened as pull request #16.

### The maintainer's answers

Put after the hand-back, on 2026-11-30, as two questions in one dialog. The questions and the choices, in the agent's wording, each with the text it would leave:

**`CONTEXT.md`'s table of research files.** "Ticket 19 wrote research/19-a-second-strict-fake-core.md, but CONTEXT.md's table of research files stops at ticket 17, so it does not list the new file. The ticket forbids editing CONTEXT.md, and editing it here would take the branch past the two files the plan allowed. What should happen to that table?"

- "Add it on this branch": "One more commit on ticket/19 adds the row below to CONTEXT.md's table, with a note in the hand-back that you authorised it. The branch diff then shows three files." Preview: ``| 19 | `research/19-a-second-strict-fake-core.md` |`` after the row for 17.
- "Leave it for later": "CONTEXT.md is not touched. The hand-back records the missing row as an open point for a later change, with this answer."
- "Leave it as is": "The table stays as it is, with no follow-up. The hand-back records the answer, and the open point is closed."

Answer: "Add it on this branch"

**`REVIEW.md`'s table of lenses.** "REVIEW.md's table of lenses gives ticket 19's kind of work, research, the lenses "Sources and reasoning", but its row names only tickets 01, 02 and 12 to 17. Ticket 19 used those lenses as its own text said to. The ticket forbids editing REVIEW.md here. What should happen to that row?"

- "Add 19 on this branch": "One more commit on ticket/19 changes the row as below, with a note in the hand-back that you authorised it. The branch diff then shows three or four files." Preview: `| Research: 01, 02, 12 to 17 and 19 | Sources and reasoning |`.
- "Leave it for later": "REVIEW.md is not touched. The hand-back records the row as an open point for a later change, with this answer."
- "Leave it as is": "The row stays as it is, with no follow-up: the ticket's own text names its lenses. The hand-back records the answer, and the open point is closed."

Answer: "Add 19 on this branch"

**What changed.** `CONTEXT.md` gained the row for ticket 19 after the row for 17, and `REVIEW.md`'s research row now reads "Research: 01, 02, 12 to 17 and 19", each exactly as previewed. Nothing else in either file changed.

- **Gate after these changes**, at `8ef539a`. The commit that records this line changes only the line itself.

  > All checks passed and the worktree is unchanged.

### Acceptance

- [x] Each outcome a write can have, and each thing the record flags, is reported with what a strict fake could do with it in place and what a test would gain or lose
- [x] The forms other libraries use for a test fake that fails in place are reported for Rust and for Python, each with its authors' stated why, its costs and its fit, or with "No stated rationale found"
- [x] The file says how a strict fake stands beside the promise that a write never fails and never blocks, and whether it can be one behaviour for both clients
- [x] The file reports options and chooses none; the specification is not edited, and no open question is resolved
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and this hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added
