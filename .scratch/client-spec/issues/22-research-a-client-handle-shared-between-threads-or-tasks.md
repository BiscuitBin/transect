# 22: Research a client handle shared between threads or tasks

**Status:** handed back on 2026-12-01: findings and analysis in the research file, no answer recommended; pushed and opened as pull request #19 at the maintainer's request

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see what comparable libraries promise when one handle, logger, recorder or client is used from several threads or async tasks at once, and why, and what users of the Rust client and of the Python client would each expect, before deciding open question 27. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20, answering open question 27 with "Research first". The option read: "As the question asks: a follow-up ticket, written on this branch, searches prior art for asyncio tasks and Rust threads and tasks, and compares what Rust and Python users expect. The question and its interim stay as they are."

Open question 27, at the time of writing, by its gist: one client handle used from several threads or tasks at once. In its words: "May one client handle be used from several threads or tasks at once? Before deciding, search prior art, and weigh what users of the Rust client and users of the Python client would each expect. The research in .scratch/client-spec/research/16-client-shape-and-failure-posture.md informs this; it covers neither asyncio tasks nor that comparison. Until decided, a handle may be used from several threads or tasks at once." Check it against `docs/specs/transect-client.allium` before relying on it.

What the specification proposes today. Check each before relying on it:

- **A handle scopes one unit of work.** Application code opens a client handle for a request, a job or a task; it scopes a tenant binding and holds no rows (`ClientHandle`). It is a block: a `with` statement in Python, a guard or a closure scope in Rust (`surface Writing`).
- **Shared until decided.** `SharedHandle`: until open question 27 is decided, a handle may be used from several threads or tasks at once.
- **Writes never fail and never block** (`NeverFailsNeverBlocks`), and a write through a handle whose block has ended is discarded and counted (`DiscardWriteThroughClosedHandle`).

What to investigate:

- **Threads.** Whether comparable Rust and Python libraries let one handle or client be used from several threads at once, what they promise (`Send` and `Sync`, locks, thread-local state), and why.
- **Async tasks.** The same for asyncio tasks and for Rust async tasks: context variables, task-local state, guards held across an `.await`, and what a handle bound to a block does when a task outlives it.
- **A tenant binding.** How comparables carry a per-unit-of-work value, such as a tenant or a span, across threads and tasks, and what happens when a handle carrying one is shared.
- **What users of each expect.** Whether any primary source states what Rust users, or Python users, expect of such a handle. Research 19 (C7) found none for a library's test fake; say so plainly if none is found here either.
- **One behaviour for both clients.** The standing guidance is one behaviour for Rust and Python. Report whether one answer can be the same in both, and what differs if it cannot.

Where to start: `research/16-client-shape-and-failure-posture.md`, "What the findings bear on", under "A handle may be shared between threads" (T1's `Send + Sync` handle, the scope guards in A2 and A3, Clippy's lint on lock guards across `.await` in D3, Python's loggers in B1), and D4 on Python's `with` and `async with`. `research/19-a-second-strict-fake-core.md`, "One behaviour for both clients", on where a failure lands across threads and tasks.

Related open questions, by number and gist. Do not resolve them:

- 27: one client handle used from several threads or tasks at once.

**Research file:** `research/22-a-client-handle-shared-between-threads-or-tasks.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the library's own authors?
2. Is anything said about what Rust or Python users expect given as a finding without a primary source?
3. Does each fit argument face the differences: a write never fails and never blocks, a handle carries a tenant binding, and one behaviour serves Rust and Python?
4. Does the file recommend or imply an answer to open question 27?

- [ ] Threads, async tasks, a carried tenant binding and users' expectations are each covered for Rust and for Python, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [ ] At least one comparable that chose otherwise is recorded with its why
- [ ] The file says whether one answer can be the same in both clients, and what it bears on open question 27, and recommends no answer
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

The work is in `research/22-a-client-handle-shared-between-threads-or-tasks.md`, beside the issues folder. This section summarises it. The specification is not edited, no open question is resolved, no code is added, and no answer to open question 27 is recommended.

### Findings

The file has three parts.

- **What the specification proposes today**, as facts with line numbers at `8e0b4d1`: the handle as one unit of work and a block, how a write finds its tenant (`tenant ?? handle.tenant`, so the handle's tenant is a default each write may override), the order of the write rules, the promises `NeverFailsNeverBlocks` and `SharedHandle`, and a reading of the rules that names no thread or task.
- **A survey**, 22 sections in three groups, each with the fields under "Citing a comparable" and four questions answered for each: explicit value or ambient context; how sharing is made safe and whether a call can block; a carried value and a per-call override; and what a use after the scope does.
  - *Rust (A1 to A9):* `metrics`, `tracing`, Clippy's `await_holding_*` lints, tokio's task-locals and `spawn`, OpenTelemetry Rust's `Context`, C-SEND-SYNC, sqlx, `reqwest` and `log`.
  - *Python (B1 to B6):* `logging` and `LoggerAdapter`, `with` and `async with`, `contextvars` and asyncio tasks, a new thread's context, `sqlite3`'s `check_same_thread`, and `asyncio.TaskGroup`.
  - *Cross-language (C1 to C7):* the OpenTelemetry API's concurrency requirements and its context specification, `std::thread::scope`, Trio's nurseries, what users are stated to expect, Go's `context.Context`, and Sentry's move from Hub and Scope to forked scopes.
  - Then the comparables that chose otherwise, relative to the interim (`sqlite3`, sqlx's connection, guards bound to one thread, tokio's task-locals, Trio, and dissent inside OpenTelemetry), the leads that did not hold, and those not examined.
- **The analysis**, which reports and chooses nothing.
  - *By candidate answer.* A handle shared; one thread or task at a time; shared in one client and not the other. Each walks the same five questions: threads, async tasks, the carried tenant binding, a thread or task that outlives the block, and what users are stated to expect. Every fit faces the three differences (a write never fails and never blocks; a handle carries a tenant binding; one behaviour serves Rust and Python). Every fit verdict is "informs".
  - *A reading that bears on every fit.* The state several threads reach at once already exists behind the handles, in their confluence, whatever the answer; the question adds one handle's own state, its unchanging tenant and its status. It is labelled a reading.
  - *One behaviour for both clients.* Either rule can be stated once in the core, with a write's outcome the same in both clients. What differs: Rust enforces in types at compile time and Python in documentation or at run time; tokio's `spawn` and `spawn_local` against asyncio's one thread; whether a new thread inherits context; what a block's end can refuse; and PyO3's own rules, which were not surveyed. Whether either rule is one behaviour under the standing guidance is left to the maintainer.
  - *What the findings bear on* open question 27, `NeverFailsNeverBlocks`, `DiscardWriteThroughClosedHandle`, how a write finds its tenant, the "guard or closure scope" guidance, and the fork rule; it decides none of them.
- **What users expect.** No primary source states what Rust users or Python users in general expect of a handle shared between threads or tasks. The file cites individual statements as such: an OpenTelemetry member's supposition and own expectation; and, on a new Python thread's context rather than a handle, statements in both directions, among them one core developer's reading of a forum thread's consensus and one participant's informal poll.
- **One answer in both clients.** "May be shared" can be the same rule in both. "One at a time" can be stated the same in both, but only Rust can enforce it with no run-time outcome; in Python it would be documentation, or a check that could not raise.

Every blockquote, 334 from 168 distinct links, was checked by machine as a substring of the saved text of the source its `Source:` line cites.

### Adversarial review

- **Reviewers.**
  - *Codex.* Every Codex review ran on codex-cli 0.172.0 with `gpt-6-astra`, the model `REVIEW.md` prefers, at Codex's default reasoning effort, in a read-only sandbox with live web search. Each session header recorded the model. The author ran on Claude Opus 5.5, so the Codex reviewers ran on the other tool, as `REVIEW.md` prefers.
  - *A second sources reviewer.* In the first round Codex's web tool could not open many of the cited pages, and `REVIEW.md` asks the sources lens to open every link. So a fresh Claude Code subagent on Claude Opus 5.5 (`claude-opus-5-5`), neither author nor triager, reviewed the same commit with the same lens. It fetched every link with `curl` and `gh api`, read-only. From the second key moment on, one ran beside the two Codex lenses from the start. This reviewer shares the author's model, which `REVIEW.md` names as the second choice; see "Open points".
- **Preflight.** Before the first review, while the survey ran, a Codex session confirmed `gpt-6-astra` in its header and quoted from two URLs: a pinned raw file and a documentation page.
- **Triage.** Every finding was triaged by a fresh Claude Code subagent on Claude Opus 5.5, never the author or a reviewer: two in the first round (one for the Codex lenses, one for the second sources reviewer) and one in each later round. The triagers read the web under the ticket's authorisation, read-only, fetched the sources themselves, and checked every quotation in their solutions by script. The author applied each triager's replacements by script, each required to match exactly once. The author then fetched each new or changed source again into a manifest of its own and re-ran the quotation checks.
- **Rounds.** Two at each key moment.
  - *First key moment*, before any fit was written: round 1 reviewed `671baa9`, with fixes in `854ffd0` and `b228460`; round 2 reviewed `b228460`, with fixes in `4aa42bd`.
  - *Second key moment*: round 1 reviewed `81d0d33`, with fixes in `cdc6877`; round 2 reviewed `cdc6877`, with fixes in `4230e04`, which no reviewer saw.
- **Before the second key moment.** The author's advisor, a reviewer model that sees the whole session, read the analysis at `522dc55`. On its advice the analysis was reconciled with the first review's fixes, which it had been drafted before. Every fit was then given all three differences, and candidate 3's two splits were laid out symmetrically. These changes are in `81d0d33`, which the second key moment reviewed.
- **Files.** The survey, review and triage files are under `ai_tmp/client-spec-research/22/` and `ai_tmp/client-spec-review/22/`, which are not committed.
- **Coverage, from each review's own table.**
  - *First key moment, round 1.* The Codex sources lens opened between none and eleven links per section, far from every link, because its web tool failed on raw files, PEPs, OTEPs and GitHub threads. The second sources reviewer opened all 120 links and matched all 227 quotations. The first triager matched all 227 again.
  - *First key moment, round 2.* The Codex sources lens opened 48 of the 50 links the round added. The two it could not, rendered pages for `Counter` and `Scope`, entered after the second sources reviewer's read; that round's triager fetched all 151 links and matched all 297 quotations, those two included, and the second key moment's Claude reviewer opened them again.
  - *Second key moment, round 1.* The Codex sources lens checked 259 quotations directly; the second sources reviewer opened all 152 links and matched all 301. Rendered docs.rs and doc.rust-lang.org pages, and some GitHub comments, did not open for Codex; the triager matched all 62 quotations under those links.
  - *Second key moment, round 2.* The Codex sources lens matched all 322 quotations; the second sources reviewer opened all 163 links and matched all 322.
  - *Reasoning lens.* Lighter: none to three links per section in the first round at each key moment, and up to 17 and 19 in the second rounds, chosen for the passages it reviewed; some GitHub API calls were rate-limited. The triagers checked those threads' quotations and speakers against their own fetches and found no mismatch.

**Every finding, and the suspicions.** 139 items in five sets. All 85 numbered findings were judged valid in whole or in part. Of the 54 suspicions, 26 were judged valid or valid in part, many of them clearances that needed no edit, and 28 invalid, chiefly coverage doubts that a triager's own fetch refuted. None was out of scope, and none needed the maintainer. "S" is the sources lens, "R" the reasoning lens, "C" the second sources reviewer.

| Moment, round | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1, 1 | S1, R sus. 1 | C3 calls sharing a scope "refused by the type system" | Valid | C3 says the scope is shared; what the bounds refuse is listed |
| 1, 1 | S2, R1 | C2's immutability inference overstates value safety and non-blocking | Valid | Narrowed to the bindings; A5's `Mutex` in a context recorded; blocking Unverified |
| 1, 1 | S3, R2 | B3: the default copy turned into task isolation | Valid | A passed `context=` is shared; the inferences scoped to the default |
| 1, 1 | S4 | A5 misses the `.await` warning in `tracer.rs` | Valid | Quoted with PR #3759's speakers; same-thread hazard noted |
| 1, 1 | S5 | B2: a second `with` raises `RuntimeError` | Valid in part | The docs and the source disagree; both quoted, Unverified |
| 1, 1 | S6, R8 | C6 row: "never stored in a struct" | Valid | The "rare case" and `net/http` quoted |
| 1, 1 | R3 | C5: a Python library can state its answer only in documentation | Valid | Run-time checks and internal locks named |
| 1, 1 | R4 | B5: leaving the block conflated with closing; lock wait missed | Valid | Both quoted |
| 1, 1 | R5 | C6 omits the caller's duty for payloads and the wait in `Err` | Valid | Quoted; the wait labelled Inferred |
| 1, 1 | R6 | C1 drops the downstream exception to `End`'s I/O rule | Valid | Quoted |
| 1, 1 | R7 | "A second close changes nothing" | Valid in part | Now "has no stated outcome" |
| 1, 1 | S sus. 6, R sus. 3 | C3's `Drop` inference too broad | Valid in part | Limited to memory safety; RFC 1066 quoted |
| 1, 1 | S sus. 1 to 5 and 7, R sus. 2 | Coverage, pins and leads not certified | Invalid | The triager matched all 227 quotations, speakers and pins |
| 1, 1 | C1 | Statements of expectation missed in linked threads | Valid | Added to B4 and C5 as individual statements |
| 1, 1 | C2, C3 | jmacd's comment cut; how the dissent ended | Valid; valid in part | Fuller quotations; the path to the 2026 wording |
| 1, 1 | C4 | Two passages lean toward a fit | Valid | Both made neutral |
| 1, 1 | C5 | Sentry's reversal missed | Valid in part | C7 added; RFC 0122 cited as unmerged |
| 1, 1 | C6 | `log`, and `metrics`' `Sync` bound, missing | Valid | A9 added; the bound quoted |
| 1, 1 | C7 | A false "only" and two line ranges off by one | Valid | Corrected |
| 1, 1 | C8, C9 | A1's hazard and authorship; A2's fuller reasons | Valid in part | Source read; reasons and defects added |
| 1, 1 | C10, C11 | A4: the PR author's reason; C1: ending a span on another thread | Valid | Quoted |
| 1, 1 | C12 | The wrong comment cited for Go's `Link` | Valid in part | Corrected |
| 1, 1 | C13 | Two Unverified items can be settled | Valid | Settled from pinned sources |
| 1, 1 | C14, C15 | The token context manager and asyncio's thread rule; speakers | Valid | Added; speakers corrected |
| 1, 1 | C sus. 1 to 4, 6 | Thread unread, RFC status, #1386, `NonBlocking`, the guard's `!Send` | Valid, some in part | Each recorded or narrowed |
| 1, 1 | C sus. 5, 7 | RFC 1066's date; research 19's paraphrase | Invalid | Both checked and right |
| 1, 2 | S1 | A4: tokio states why a task must be `'static` | Valid | Quoted |
| 1, 2 | S2 | C3: every panic becomes a panic of `scope` | Valid | Limited to automatically joined threads |
| 1, 2 | S3, R2, S sus. 4 | A copied context shares the objects bound in it | Valid | Shallow copy and post 6 added, as a report |
| 1, 2 | S4 | PEP 567 does discuss threads | Valid | Corrected |
| 1, 2 | S5, R3 | A9: a lock as a necessity | Valid | Made conditional |
| 1, 2 | R1 | B3: "cannot be reached directly" framed as current | Valid in part | `Task.get_context()` recorded |
| 1, 2 | R sus. 1 | C7's adopted and proposed text run together | Valid in part | The RFC's wording separated |
| 1, 2 | S sus. 1 to 3 and 5, R sus. 2 and 3 | Rendered pages, pins, roles, quotations unchecked | Invalid | The triager fetched all 151 links and matched all 297 |
| 2, 1 | S1 | `metrics`' atomic add may take a lock on 32-bit targets | Valid | Qualified in A1 and the analysis |
| 2, 1 | S2, R3, C12 | OpenTelemetry context treated as only ambient | Valid | Explicit or implicit, in C2 and the analysis |
| 2, 1 | R4 | The tenant fit ignores OTEP 4931's stated cost | Valid | Allocation cost recorded, with nothing on waiting |
| 2, 1 | S3, C6 | The closing section drops the SHOULD after `End` | Valid | Restored with its exception |
| 2, 1 | S4, C10 | One reason given for both of tokio's bounds | Valid | Separated |
| 2, 1 | S5 | A7 misses sqlx's reason for one shared pool | Valid | Quoted |
| 2, 1 | R1 | Exclusive use conflated with thread affinity | Valid | Candidate 2 separates them |
| 2, 1 | R2, C1 | tokio's one-thread runtime and `spawn_local` omitted | Valid | Added |
| 2, 1 | C2, C22 | Language-specific stated reasons missed | Valid in part; valid | Candidate 3 and "One behaviour" report them |
| 2, 1 | C3 | The Discourse thread: one speaker twice, post 35 missed | Valid | Corrected and added |
| 2, 1 | C4, C18 | rust-prometheus; #1386's costs | Valid in part | Leads not examined; costs recorded |
| 2, 1 | C5 | Issue 4867's other reasons; MrAlias's reservation | Valid | Quoted |
| 2, 1 | C7 | Absences with no recorded search | Valid in part | Searches recorded or claims narrowed |
| 2, 1 | C8 | "The one reversal" | Valid | Reworded |
| 2, 1 | C9 | Qualifiers and Inferred labels dropped | Valid | Restored |
| 2, 1 | C11 | No Clippy lint flags these guards by default | Valid | Corrected |
| 2, 1 | C13 | Roles stated too strongly | Valid | Corrected |
| 2, 1 | C14 | "One confluence" not in the comment | Valid | Reworded |
| 2, 1 | C15, C16, C17 | Order of statements; `tracing`'s fourth line; PR 1557 | Valid, one in part | Corrected |
| 2, 1 | C19, C20, C21 | PR #2126 dissent; `reqwest`'s reason; PR 1555 | Valid | Added or reworded |
| 2, 1 | R sus. 1, C sus. 1 | A lean through presentation; the reading used one way | Valid in part | The reading applied to both candidates |
| 2, 1 | R sus. 2 | "Would have to" introduces a discard rule | Valid in part | Now "could not raise, such as" |
| 2, 1 | other suspicions | Clearances, rendered pages, unopened comments | 9 valid or in part, two with edits to B4; 4 invalid | The triager matched the 62 quotations under unopened links |
| 2, 2 | S1, R2 | sqlx and `sqlite3` given a "protocol" reason | Valid | Each comparable's own reasons stated |
| 2, 2 | S2 | Trio's system tasks | Valid in part | Scoped to nursery tasks; the exception quoted |
| 2, 2 | R1 | Thread binding called narrower than one at a time | Valid in part | Called a different restriction |
| 2, 2 | C1, C2 | dashpole's role; jack-berg's stated reasons | Valid | The project's record cited at a commit; reasons quoted |
| 2, 2 | C3, C4 | `log` listed as explicit; `reqwest`'s absence unsearched | Valid | Corrected |
| 2, 2 | C5, C6 | tokio PR #2126 dissent; gh-154564's closing reason | Valid | Quoted |
| 2, 2 | C7, C8 | "The nearest" statement of expectation; #1386's follow-up | Valid in part | Balanced; the follow-up quoted |
| 2, 2 | C9, C10 | Candidate 3's "every language"; small wordings | Valid, one in part | Corrected |
| 2, 2 | suspicions | Roles on the comments' dates, MrAlias's role, "a better design" | 4 valid or in part | Recorded as caveats or open points |
| 2, 2 | suspicions | `git blame`, quotations, clearances, the 32-bit fallback | 9 invalid | Checked and right, or no defect |

### Open points

- **What the file leaves to the maintainer.** Open question 27 itself, and whether "may be shared", "one at a time" or a split between the clients counts as one behaviour under the standing guidance. The file reports what differs between the clients under each, and decides none of them.
- **The last round was not reviewed after it was applied.** The fixes in `4230e04` passed the quotation checks and were read by the author afterwards, which led to one more change, committed with the corrections to this hand-back: candidate 1's statements of expectation now give both directions, as the closing section does. No reviewer saw either.
- **A reviewer on the author's model.** The second sources reviewer ran on Claude Opus 5.5, the author's model, because Codex's web tool could not open many of the cited pages. `REVIEW.md` prefers the tool the author is not running on, and Codex reviewed both lenses in every round beside it.
- **Review depth.** The Codex reviewers ran at Codex's default effort, and the reasoning lens opened fewer links than the sources lenses (see "Coverage").
- **Not surveyed.** PyO3's rules for sharing a class it exposes between Python threads, which bear on how the Python client could carry either answer; how threads and tasks fare across a fork, which ticket 08 owns; and the leads under "Leads not examined", among them slog, structlog, httpx, OpenTelemetry Python's context, `requests.Session` and rust-prometheus's local counters.
- **The survey reports are files the subagents wrote.** Their returned messages were cut short in transit, so the files under `ai_tmp/client-spec-research/22/<group>/REPORT.md` are the record. They were machine-checked before condensing, and the opening of each returned message matched its file. Two triagers and a reviewer were asked to write their full text to a file for the same reason.
- **Unverified items** stay marked in the research file, each with where was looked. Examples: whether `metrics`' 32-bit lock fallback is reached on a given target; which exception a second `with` of a `@contextmanager` object raises at 3.15.2; the speakers' roles as of the comments' dates, since GitHub's association field and OpenTelemetry's community record are read as they stand today; and whether any OpenTelemetry SDK implements OTEP 4931.
- **Read dates.** The sources were read on 2026-12-02 (UTC), which was 2026-12-01 in the maintainer's local time.

### Gates and files

- **Baseline**, at `8e0b4d1`, with its log under `ai_tmp/`, which is not committed:

  > All checks passed and the worktree is unchanged.

- **`just check-docs`** passed after the draft and after every round of fixes.
- **Quotations.** After every round, every blockquote was checked by machine against the saved text of the source its `Source:` line cites, with a negative control that failed as it should: 334 at the end, from 168 distinct links. Every phrase quoted in the prose was checked against the saved text and the repository files cited; those it could not pair are this file's own headings, the subagents' leads, a forum user title, a thread title, a pull-request title, a rhetorical question, and phrases with an ellipsis, each checked by hand.
- **`/code-review`** (low, on `main...HEAD`, at `845c5a7`) reported one nit: these two gate lines still read "pending". It read the ticket's hunk in full; the diff holds only Markdown, with no code for it to check, and it did not read the research file line by line.
- **Final**, at `d702239`, the research file and this hand-back as reviewed, fixed and corrected. The commit that records this line changes only the line itself.

  > All checks passed and the worktree is unchanged.
- **Changed files:** `git diff main...HEAD --stat` shows only this ticket and its research file. The specification, `CONTEXT.md`, `REVIEW.md` and the other tickets are unchanged. No code was added. At the maintainer's request the branch was then pushed and opened as pull request #19.

### Acceptance

- [x] Threads, async tasks, a carried tenant binding and users' expectations are each covered for Rust and for Python, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [x] At least one comparable that chose otherwise is recorded with its why
- [x] The file says whether one answer can be the same in both clients, and what it bears on open question 27, and recommends no answer
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added
