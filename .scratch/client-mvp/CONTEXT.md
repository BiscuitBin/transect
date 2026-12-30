# Building the MVP: shared context for the plan and its tickets

Read this before you work on anything in this folder. It holds what the plan for building the client's MVP rests on: the maintainer's request and answers word for word, the rules the planning keeps to, and where each piece of the plan lives.

[Decision 0013](../../docs/decisions/0013-client-mvp.md) says what the MVP is. This folder says how it is built and in what order. Nothing here adopts a behaviour or changes decision 0013. Where the two differ, decision 0013 wins.

## Where things stand

- **Decision 0013 is approved and not yet on main.** The maintainer approved it on 2026-12-18 UTC (2026-12-17, US Pacific). Ticket 42's hand-back records the approval.
- **The approved text** is the one in commit `a42de38`, the tip of `ticket/42-draft-the-mvp-decision-record`: decision 0013 with SHA-256 `a0c84c6208959d5928f6edc19bb9460c998ed4a630282b48c23a17778b3bb8eb`, and `AGENTS.md` with SHA-256 `fa261efeb1fcf3692b605dd495e70987b864536e35a7c58f87ba6073b32a360e`. This branch, `plan/client-mvp-build`, is cut from that commit. It adds three things to `AGENTS.md`, so that file's hash differs here: a line in the project map for this folder, `just py-pyright` among the recipes for a Python change, and the block for picking up a ticket under `.scratch/client-mvp/issues/`. The plan the maintainer approved names the first word for word and says of the third that the tickets come "with an `AGENTS.md` block for picking one up": they approved that there would be one, and have not been shown its wording. The second follows their answer on pyright. (Until 2026-12-18 this line said two things and left the block out.) Decision 0013 changes only by the maintainer's decision.
- **A departure, named.** Ticket 42 says that planning stays blocked until decision 0013 is approved and merged to main. The maintainer asked for the planning now, in the message below. That lifts the block for planning only. **Product code still waits for the merge.** Nothing in this folder is product code.

## What the maintainer asked for

Typed on 2026-12-18 at 01:34 UTC (2026-12-17, US Pacific), after the maintainer was shown decision 0013 as a visual report. The whole message:

> Before doing making anymore changes commit our existing changes.
>
> Overall, the MVP plan that was presented to me in that artifact is approved and makes sense.
> I would like to think through and discuss the exact implementation plan and order a little bit more.
>
> 1. For the python client/interface I would like to fully stub it out ahead of time so that we can confirm that we have the same vision and so that we can more easily verify the rust bits once they are done and available (I'm a python SWE).
> 2. I would like to break down libtransect into its primary components/interfaces, then break those down into their constituent components and interfaces.  The goal here is to have confidence about each individual component, make sure that they're broken down into reviewable, understandable bits that have well-defined and well-factored responsibilities.
>   1. As you are doing this consider what are some common generic shapes within the implementation (e.g. queues, maps, etc.) that can be considered independently.
> 3. ^ review the components and consder what existing packages, crates, OS features, etc. that we can leverage so that we are only building things that we need to build and leaning on well tested/used code/software when and where possible (making tweaks to our requirements were needed / acceptable).
> 4. Ensure that we are making affective use of the duckdb/other components and their features so as to minimize the amount of stuff we need to build / test (where advantageous).
> 5. Borrowing from The Pragmatic Programmer book's concept of "Tracer Bullets" consider what end-to-end vertical slices we can build so that we can test/verify/course-correct sooner. These vertical slices do not need to span from rust to python (though that can be nice).
>
> you can ask me questions to ensure we are aligned on the goal and desired outcomes.

The second line is the approval of decision 0013. The five numbered points are the request this folder answers.

### The four answers

One dialog, answered on 2026-12-18 at 01:44 UTC. "(Recommended)" is part of the label the maintainer was shown. Two answers were typed, and are given as typed.

**Python stub.** For the Python client, how much should I write before any Rust exists? Decision 0013 already asks for the whole public API as a type stub that you approve first.

- Answer: "Stub, scenes and tests (Recommended)"
- The option's description: The full stub, three or four short example programs that use it the way the first application would (parent, task, tests with the fake reporter), and pytest tests written against it. The Rust work is then done when those tests pass. Most to read, but it shows the API in use, which a stub alone does not.

**pyright.** The stub must pass both mypy and pyright, and you asked ticket 38 to verify that typed keys and tenants infer well in both. pyright is not installed in this repository. How should I check the stub proposal?

- Answer: "Option 3, add pyright now. lets also test against astral's `ty` type checker."
- Option 3 was "Add pyright to the repo now": Pin it in pixi with its recipe as part of this work. That is a tooling change made before decision 0013 is merged, and it needs `just lock`, which reaches the network.
- `ty` was in no option. The maintainer added it.

**Web access.** To find crates, OS features and DuckDB features we can lean on, I need to read current documentation. So far I have had no web access in this worktree. What may I use?

- Answer: "Option 1. Have `agy` Neon perform the initial  wide sweeping searches for you. You can spin up more than one remote session of antigravity (`agy`), or you can optionally have one session make use of a swarm."
- Option 1 was "Read-only web for me and reviewers (Recommended)": I read docs.rs, crates.io, DuckDB's documentation and source, and Astra and Neon do the same when they review. Nothing posts, files or signs in, and nothing about this project goes in a request. Each claim is labelled read or measured.
- The remote sessions of `agy` were in no option. The maintainer added them.

**Planning home.** Where should the implementation planning live while we discuss it? Ticket 42 puts the build plan out of scope, so I would keep it apart from the decision record's branch content.

- Answer: "New ticket folder, new branch (Recommended)"
- The option's description: A folder `.scratch/client-mvp/` with its own CONTEXT.md, committed on a new branch stacked on this one, so ticket 42's branch can merge alone. You get a visual report to discuss; what we agree becomes build tickets there, one per slice.

### What the answers changed in the plan

- **Three type checkers.** pyright joins the repository's tools now, before decision 0013 is on main, with its own recipe. `ty` is checked too. Whether `ty` becomes a gate is the maintainer's to decide: until then its result is reported and fails nothing.
- **Wide searches go to remote `agy` sessions** with Neon, each with a written brief and one output file under `research/`. The planning session follows leads itself, read-only, and checks each claim it uses.
- **This folder and this branch.** Ticket 42's branch can merge without the plan.

## The maintainer's answers on the Python API, 2026-12-18 03:10 UTC

Asked in a dialog after Report 1, "The Python API, in use" (`api/`, shown as an interactive page). Each answer is verbatim.

**Write call.** "Report 1, choice 1 (Python API proposal): how should a write be spelt? Typed the obvious way, client.write(table, row) fails every correct call in all three checkers (measured), so the stub must use one of these three."

- Answer: "Keep client.write(table, row) (Recommended)"
- The option's description: The call ticket 38 chose; the stub has this. Measured: mypy 2.4.0 and pyright 1.1.414 pass; ty 1.4.0 falsely reports 3 of 11 correct calls (a keyed write passing two dicts written in place; 22 such reports across the proposal). 9 of 11 planted mistakes reported by every checker.

**Handle tenant.** "Report 1, choice 2: should a type checker check the tenant given to get_client(tenant=...)? A tenant named on a single write is checked either way."

- Answer: "Why not make it similar to the write call? lets consider what that would look like and what the tradoffs would be."
- The options were "Loose: any mapping (Recommended)" and "Typed: Client[Tenant]". The maintainer chose neither. The question is open: `research/typing-spike.md`, "The handle, checked the way the write is", measures what they asked for.

**Rest of the API.** "Report 1, parts 5 to 7: do you approve the rest of the Python API as the stub has it? That is the eight named choices (calls, settings, timedelta times, DETECT for 'not given', exceptions, logger name 'transectpy', transect_ log fields, write() with no argument) and the ten small ones. Decision 0013 lets no public Python name be built until you approve."

- Answer: "Approve as shown (Recommended)"
- The option's description: All 34 names as in the stub. Measured: a script places all 236 items of the specification's ten surfaces (111 in the stub, 125 not public, each with a reason); mypy and pyright pass on the stub, six scenes and 91 tests.

**ty.** "You asked to also test against Astral's ty. It is pinned (1.4.0) and runs as 'just py-ty'. Measured: it reports 22 false errors on the proposal (all one kind, if choice 1 keeps the call) and 2 on scripts/check_agents.py. Should ty fail the gate?"

- Answer: "Report only (Recommended)"
- The option's description: As now: 'just py-ty' prints what ty finds and fails only if ty itself breaks or its control stops firing. 'just check' does not run it. Revisit when ty handles two dict literals in one call.

What this settled: the write's spelling, every name in the stub apart from how a handle takes its tenant, and that `ty` reports and fails nothing. It left the handle's tenant open.

### The handle's tenant, asked again and answered 2026-12-18 04:14 UTC

The four variants of `research/typing-spike.md`, "The handle, checked the way the write is", were measured and shown in Report 1 first.

"Choice 2 again, after measuring your question. A handle can be checked the way a write is, if a 'scope' declared once from the tenant's TypedDict carries the call's signature: org_project = confluence.scope(OrgProject), then confluence.get_client(org_project, {"org": "a", "project": "b"}). How should a handle take its tenant? This need not be decided now: only the stub's get_client and the first slice's ticket wait on it. A fourth measured variant (a scope that keeps mypy's write messages but reports one correct call) is in the report; name it under Other if you want it."

- Answer: "Declared scope, checked in full (Recommended)"
- The option's description: Measured: mypy and pyright pass all 13 correct calls with a bare dict on the handle; all 12 planted mistakes are reported, including a misspelt level, a missing level and a write with no tenant anywhere. Costs, measured: mypy words every mistake on a write as 'No overload variant of write' (pyright and ty still name the key); ty's false reports go from 3 to 4. Costs, read from the stub: one new call and name (scope, Scope), and Client becomes Client[Tenant] in annotations. My recommendation changed because this variant works; when I recommended loose I had only measured ones that fail.
- The other options: "Both spellings", "Stay loose", "Ask Astra and Neon first".

What this settles: `Confluence.scope(TenantClass)` and `Scope` join the API (35 names); `get_client()` opens a handle with no tenant and `get_client(scope, {...})` one with a tenant; `get_client(tenant=...)` is gone; `Client` is `Client[Tenant]`. `get_client(tenant=...)` was the spelling in ticket 38's hand-back ("`with confluence.get_client(tenant=...) as client:`"); this answer replaces it, as a change the maintainer chose. Ticket 38 also left a caveat to check in planning: typed tenants "as long as it doesn't end up being too much of a pain". This is that check.

What the maintainer approved is the scope as Report 1 showed it, and the rest of the stub as it stood. They have not read the stub since it changed. Four things in it were chosen after the answer and not put to them:

- `Confluence.scope` checks nothing and stores nothing at run time. The specification has no rule for it.
- A tenant-free table is `Table[Row, None]`, as before, and needs no class of its own (measured: variant G6).
- A handle with no tenant is `get_client()`, typed `Client[None]`.
- A cost the dialog did not show: a tenant held as a plain `dict[str, str]` needs an annotation or a cast before `get_client` takes it (measured: B14).

Each is in `api/DECISIONS.md`, choices 21 to 24, for the maintainer to overrule.

## Tickets first, 2026-12-18 04:36 UTC

While the component map was being written, the maintainer wrote: "Don't implement the changes yet. First create tickets." and ran `/to-tickets`.

The first plan had put a second visual report, a review of it by Astra and Neon, and dialogs on the cut before the tickets. This message put the tickets before any implementation. It did not waive the report or the review: both were still owed when the tickets were first written, and commit `b4b32bc` holds the tickets as they stood before either. The breakdown was shown as a list and as a map of what blocks what, and put in a dialog at 04:55 UTC. Each answer is verbatim.

- "The proposed breakdown is 23 build tickets (listed in my last message and on the map page). Each is meant to fit one fresh working session. Does the granularity feel right?" Answer: "About right".
- "Are the blocking edges right? The rule I used: a ticket is blocked only by tickets whose behaviour it cannot be built or shown without. Three edges are judgement calls, named in the options." Answer: "All as proposed".
- "Should any tickets be merged or split before I write the files? Pick any that apply, or name others under Other." Answer: "None: write them".

What the maintainer approved is the list of 23: each ticket's title, what blocks it and what it delivers. They have not read the acceptance criteria, the "Check first" items or the components and slices in `plan/plan.json`. No product code is written, and none starts before decision 0013 is on main.

### Corrections to the approved breakdown

A check of the breakdown after the approval found four faults. Each is corrected, and recorded here as a correction and not put again: none changes a ticket's title or what it delivers.

- **Ticket 06, the host log, blocked nothing**, so the last ticket could be done without it, although tickets 14 and 16 log. It now blocks both. `check_plan.py` fails if any ticket but the last blocks nothing.
- **Ticket 22 also waits on ticket 09.** One of its tests starts a subprocess that names the test receiver's address.
- **Two rules moved to ticket 16**, the first ticket that needs them: `CountSweptRowsLost` from ticket 20, because a refused file that was swept is counted through it, and `EndPushWaitForFinalPush` from ticket 10, because it ends a wait that only a failed push starts.
- **The tickets said which tests they make pass by group, and some groups were wrong.** Each of the 91 tests of the API proposal is now mapped to one ticket in `plan.json`, each ticket lists its own, and `check_plan.py` compares the ticket files with the plan.

### The review of the plan, round 1, and what it changed

Astra and Neon reviewed the plan and the 23 tickets at commit `134ab53`, and four subagents that wrote neither triaged what they found. `reviews/plan-round-1.md` lists each finding with its verdict, its resolution and the model. Of 52 findings, 49 were valid in whole or in part.

Three of the changes touch what the maintainer approved as a list. Each is made in the files, because a ticket could not be built or shown without it, and each is put to the maintainer, because together they change the shape they answered on:

- **Ticket 15 now waits for ticket 13.** The second run of done-check case 2 can leave an unclosed file, which only ticket 13 can sweep.
- **Ticket 16 now waits for ticket 15.** Done-check case 4 says "a block ends within its limit" while the receiver is down, and a block that asks for a final push ends then only at the shutdown limit. The longest chain of tickets goes from 12 to 14 (measured by the triage).
- **`DiscardWriteWhileClosing` moved from ticket 04 to ticket 08.** A fake run is never closing between two steps, so the rule cannot be reached in ticket 04.

Fourteen tests of the API proposal changed, and three joined another ticket. The maintainer approved the proposal with its tests as type-checked, never run. A changed test still tests what its docstring says: the specification wins over a test that contradicts it, and a test that could not pass on a conforming client was a fault in the test.

The components changed in one place the maintainer has not seen: the hand-over is two threads in a sweeping run, as the specification's guidance (Derived) has it, not one.

### The review of the plan, round 2

Astra and Neon then read what round 1 changed, and all 91 tests against the ticket each joins, at commit `72d36ab`. Three subagents that had written none of it triaged the 17 findings, and all 17 were valid in whole or in part. `reviews/plan-round-2.md` lists them. This was the last round: what it changed was checked by the gates and read by the author, and by no reviewer.

No approved edge, rule or delivery changed in round 2. Three things in it the maintainer should know:

- **One test no longer shows what its name says.** Nothing in Python can hold the data writer, so no Python test can make a queue fill. `test_a_full_queue_refuses_the_fullest_table_and_evicts_for_the_others` now asserts only what holds at any pace of the writer. The refusal and the eviction are shown in the core's tests, and ticket 14 says so.
- **Ticket 10 has a stand-in.** From ticket 10 to ticket 16 a push that does not end in a confirmation has no rule, and two tests make one every run. Until ticket 16 such an attempt ends and its claim takes no further part in the push line. Ticket 16 takes the stand-in out. It is a note on build order: the specification has no such behaviour and no build ships it.
- **A push answer that comes too late has no rule until ticket 21.** Until then it changes nothing, its claim stays held, and the process starts no other push. A test that ends a block at the shutdown limit can meet this, seldom. Moving the three rules for it to ticket 16 would remove it, and that is put to the maintainer.

Five tests and one helper that three others share changed in round 2: four so that they pass whatever an earlier test left on the process and whatever block size the build chooses, and the one above. After the round the author found one more test that could leave a push answer in the air as its block ended, and gave it one more wait. In all, 18 of the 91 tests changed (measured).

### Stub choices 21 to 24

Approved. Choices 21 to 24 of `api/DECISIONS.md` were made after the maintainer's answer on the handle's tenant. They were put to the maintainer on 2026-12-18, and the answer is below: "Approve all four (Recommended)". Tickets 03 and 04 build them as the stub has them.

## The maintainer's answers on the plan, 2026-12-18 07:23 and 07:32 UTC

After both review rounds the maintainer was shown the plan as a visual report: the components, what is built and what is leaned on, the slices, the tickets, what the reviews found, and six questions. The questions were then put in two dialogs. Each question and each answer is verbatim.

Answered at 07:23 UTC:

- "Four choices in the Python API stub were made after your answer "Declared scope, checked in full" and never shown to you. (21) `confluence.scope(OrgProject)` checks and stores nothing at run time: it exists for the type checker. (22) A tenant-free table is `Table[Row, None]`, with no class of its own. (23) `get_client()` with no tenant gives `Client[None]`; a write through it to a tenant table must name a tenant or the checker reports it, and at run time the row is kept unattributed. (24) A tenant held as a plain `dict[str, str]` is a checker error at `get_client` unless annotated or cast (measured). Tickets 03 and 04 build none of the four until you answer. Do you approve them?" Answer: "Approve all four (Recommended)".
- "The review changed three things in the ticket list you approved with "All as proposed": ticket 15 now waits for ticket 13; ticket 16 now waits for ticket 15; and the rule DiscardWriteWhileClosing is built in ticket 08, not ticket 04. The first and third have no other way (the burst case can leave an open file only ticket 13 sweeps; a fake run is never closing between two steps). The edge from 15 to 16 has another way, at a cost. Do you accept all three?" Answer: "Accept all three (Recommended)".
- "Round 2 found two stretches of the ticket order where a push answer has no rule yet. Tickets 10 to 16: a push that fails. Ticket 10 now tells its worker to build a stand-in (the attempt ends, the file is kept, its claim leaves the push line), which ticket 16 removes; the specification has no such behaviour and no build ships it. Tickets 16 to 21: an answer that arrives after its run was cut off changes nothing and its claim stays held, so that process pushes nothing more. How should the tickets handle the two?" Answer: "Stand-in, move late rules (Recommended)". That option read: "Keep ticket 10's stand-in. Move the three late-answer rules from ticket 21 to ticket 16, the first that can reach one: ticket 16 goes from 7 rules to 10, ticket 21 from 8 to 5, and each ticket's delivery sentence changes to match. The second gap is gone."
- "Three risks are first met late in the ticket order. Each early check below is new work that no decision assigns, so it is yours to add. Which should be checked earlier? Pick any, or the last option for none." Answer, all three: "Log from our own thread (Recommended)", "Large rows, memory limit (Recommended)", "Eight tasks at once (Recommended)".

Answered at 07:32 UTC:

- "Which HTTP client does ticket 10 build on? This need not be decided now: nothing before ticket 10 uses it. Decision 0013 expects "a small blocking HTTP/1.1 client, without TLS", leaves its crate to the build, and says "A Rust logging crate is ruled out for the MVP". The two meet in `ureq`: it cannot be had without the `log` crate (read here, in its manifest). Choosing `ureq` therefore means reading that sentence as "the client uses no logging crate", not "none is in the lockfile"." Answer, typed: "In case it affects this and other choices, should we use tokio? would it help make things easier/more correct? Look at how apache datafusion uses it for both IO and compute. https://tokio.rs have a fresh agy Neon session perform the research (in another rex pane) and you evaluate. "
- "May a build ticket that adds a dependency run `just lock` and `just sync`? Both reach the network, and AGENTS.md lets a network recipe run only when the task authorises it. Tickets 01, 02, 03 and 07 add a dependency, and tickets 04, 05 and 10 may. Today each of 01, 02, 03 and 07 names a wait on this answer." Answer: "Tickets say authorised (Recommended)".

### What the answers changed

- **Tickets 03 and 04** no longer wait: the four stub choices are approved, and `api/DECISIONS.md` says so.
- **Tickets 08, 15 and 16** no longer wait: the two edges and the moved rule stand.
- **`IgnoreLateConfirmation`, `IgnoreLateRefusal` and `IgnoreLatePushFailure` moved from ticket 21 to ticket 16**, and from slice 6 to slice 7. Ticket 16 has 10 rules and ticket 21 has 5. What each delivers changed to match: ticket 16 gains "A push answer that comes after its run was cut off frees the claim and moves the wait, and changes no count and no log", and ticket 21 is now about an opening or a delete, not a push. Ticket 10 keeps its stand-in until ticket 16.
- **Three checks are made earlier.** Ticket 07 proves, with a record made only for the test, that a record made on a thread of ours reaches Python's `logging`. Ticket 02 measures large rows under a memory limit once, small. Ticket 12 writes down the time and each task's peak memory with eight tasks storing and pushing. Ticket 23 still repeats the last two at full size.
- **Each ticket that adds a dependency says that `just lock` and `just sync` are authorised** for the dependencies it names, and for nothing else: tickets 01, 02, 03 and 07, and tickets 04, 05 and 10 for what they may add.
- **The HTTP client is not chosen.** The maintainer asked first whether the client should use tokio. A fresh remote agy Neon session did that research: `research/06-should-the-client-use-tokio.md`. The planning session's evaluation is `research/06-evaluation.md`. The question went back to the maintainer with both: see the next section.

Still the maintainer's to decide, and named in the tickets that wait on them:

- The HTTP client, and with it whether the client uses tokio. The maintainer decides it in ticket 10: see the next section. There are four candidates: `ureq`, `reqwest`'s blocking client, hyper on a tokio runtime inside the pusher's thread, and a small client of our own on `std::net`. `research/06-evaluation.md` compares them.
- Arithmetic overflow (ticket 03): the open-decisions entry comes due with the first counters and positions.
- What to do if the wheel cannot import on `wolfi-base` as built (ticket 01).
- Whether every receiver must read a whole request before it answers (ticket 10), which would bind the real collector too. The test receiver does, for a refusal it was told to give (ticket 09).
- Whether decision 0013's sentence "A Rust logging crate is ruled out for the MVP" is changed to match the maintainer's note of 2026-12-18. It is asked with the choice of HTTP client in ticket 10, if the client chosen brings in a logging crate.
- How the core's memory is shared between threads. The maintainer decides it in ticket 03, whose worker asks first: see "The maintainer's answers on the lock, closed files, ticket wording and PR 68" below.
- Whether the client limits how many WARNING records it logs beyond what the adopted rules already do (tickets 06, 16, 19 and 20): see "The maintainer's note on how many warnings the client logs" below.

## The maintainer's answer on tokio and the HTTP client, 2026-12-18 08:21 UTC

Asked after the tokio research and its evaluation were shown as a page. The options were "Own client, std::net (Recommended)", "hyper on tokio, in pusher", "ureq, log compiled in" and "Decide at ticket 10".

- "Which HTTP client should the pusher use (ticket 10)? This also answers your tokio question: the research found the pusher is the only place tokio would change anything. The core, the data writer, the thread that looks for leftovers, the waits and the tests would be the same with it. DataFusion's stated reasons (use every core, many network reads at once) do not fit a client that stores one batch and makes one push at a time. It need not be decided before ticket 10. My recommendation changed from ureq after the research. The evaluation is the page "Should the client use tokio?" (opened in your browser, and at https://claude.ai/artifact/Uy7LSUDneahPpeoTqgkyZX) and research/06-evaluation.md." Answer, typed: "Lets decide in ticket 10. Note that for the mvp it's ok if a dependency logs if it allows us to simplify and write less code. What about reqwest? https://docs.rs/reqwest/latest/reqwest/"

### What the answer changed

- **The HTTP client is decided in ticket 10.** Ticket 10 keeps its external precondition. Its first check now says that the choice is put to the maintainer when the ticket is picked up, before anything is built on a client, and names the one measurement nobody has made on macOS.
- **A dependency may log.** The maintainer's words: "for the mvp it's ok if a dependency logs if it allows us to simplify and write less code". Decision 0013 says "A Rust logging crate is ruled out for the MVP", and that sentence stands as written: this file records the note, and whether to change the record is the maintainer's. The planning session reads the note this way, and the reading is its own: a dependency may bring in a logging crate and use it, where that lets us write less code; the client's own records still reach Python's `logging` through its own queue (ticket 06) and through no logging crate. So `log` or `tracing` in a candidate no longer counts against it, and code we would have to write does.
- **`reqwest` is a fourth candidate.** `research/06-evaluation.md` gained a section on it, written after the answer, and says how the note changes what the planning session recommends: no longer a client of our own.
- **Ticket 10's wait says who asks.** Its external precondition now reads: "The maintainer's choice of HTTP client. Whoever picks this ticket up asks for it first, as "Check first" says, and starts nothing else until it is answered." Without that, a worker who keeps to `AGENTS.md` would never reach the check that asks.
- **The test receiver reads a whole request before a refusal it was told to give** (ticket 09), so that every candidate client can read it. That binds the test receiver only.
- **Nothing else moved.** No rule, edge or test changed. `plan.json` changed only in what `drivers.http` says it may lean on and in the wording of ticket 10's wait.

## The maintainer's note on how many warnings the client logs, 2026-12-18 09:04 UTC

Typed while reading the page "How the MVP is built". Verbatim:

> "Also, make sure that it is noted somewhere that we should consider managing the number of warning log events we emit. So we don't span the host/user."

The planning session reads "span" as "spam". The note asks for the matter to be considered. It decides nothing, and nothing in the plan changed for it: no rule, ticket or test.

What the adopted rules already limit (read in `docs/specs/transect-client.allium` and decision 0013, "The first failure of a kind is logged at once, and the total when the run ends"):

- **A kind of loss, for a table:** two records for each run, one at the first and one with the total at the end (`LogRecord`; ticket 06).
- **Failed pushes:** two records for each run, covering its own files and swept ones (`FailedPushWarning`; ticket 16).
- **Failed deletes:** two records for each run (`FailedDeleteWarning`; ticket 20).

What they do not limit (read in the same file):

- **One record for each file, with no limit on how many:** a file the receiver refused (`RefusedFileWarning`, ticket 16), a file that cannot be opened (`UnreadableFileWarning`, once for each file in each run, ticket 19), and a swept file deleted unconfirmed (`SweptFileWarning`, tickets 16, 20 and 21). A receiver that refuses every file gives one record for each file pushed.
- **Every limit above is for one run.** A parent and eight tasks are nine runs, each with its own records for each table and kind, and each new run starts again.

A limit on the records for each file, or one across runs, would change adopted rules. That is a proposal for the maintainer, not an edit a ticket may make. It comes due with ticket 06, which builds the path every record takes, and again with tickets 16, 19 and 20, which build the records for each file. Whoever picks one of those up raises it before building.

## The maintainer's questions on the core's lock and on a queue of closed files, 2026-12-18

Pasted while reading the page "How the MVP is built", about the step then titled "The file closes, whole" and its note "the core's lock is held for this step only". Verbatim:

> "why is there a lock at all? Shouldn't the data writer thead be handling closing and switching to a new DB file and while it is doing that it is not consuming from the queue?
> Also, shouldn't the now closed duckdb file be added to another queue (the qeueue that the "pusher" will pull from)?"

What the planning session answered, each part read in `plan/plan.json`, the tickets or the specification, and none of it built or measured:

- **The close is as the maintainer describes it.** The data writer thread makes the DuckDB call itself with the core's lock released, and takes no batch meanwhile (`runtime.writer`; ticket 08, "never during a call into DuckDB"). The page's note was wrong, not the plan.
- **The one lock is the plan's choice.** Neither decision 0013 nor the specification names a lock on the core. Ticket 03 builds the core "behind one lock", and ticket 07 may change its shape for a forked child. Several smaller locks, one for each part, are the other course.
- **A closed file reaches the pusher through the core.** The pusher asks the core what to push next (`runtime.handover`, `core.push`). Whether the core keeps closed files as a queue is decided nowhere, in the plan or the specification. Whatever it keeps cannot forget a file once it is handed out: a disk limit can delete a waiting file (`DeleteOwnFileAtLimit`), a failed push leaves its file the oldest of its folder (`FailPush`), and a parent learns of a dead task's files only from the disk (`SweeperClaimsLocation`).
- **A gap.** The plan does not say how the pusher learns that a file has just closed. It says only that the pusher wakes for its retry wait.

The planning session's first answer on the page said the line of closed files was "the core's record of the folder, not a second queue the writer fills". The review below found that neither the plan nor the specification says so, and the page no longer does.

When this was written both questions were open, and nothing in the plan or the tickets had changed for them. Astra and Neon were then asked for advice, and the maintainer answered both on 2026-12-18 at 10:55 UTC: see "The maintainer's answers on the lock, closed files, ticket wording and PR 68" below.

## The review of the page, round 3, 2026-12-18

The maintainer asked for an adversarial review of the page and its diagrams by Neon and Astra. The page is scratch under `ai_tmp/` and is not committed: this section is the record.

- **Reviewed:** the built page, its sources and 42 screenshots, by Astra (Codex, the conformance lens, 23 findings) and Neon (agy, the breakage lens, 29 findings), each in its own fenced copy. Both copies were unchanged afterwards (hashes compared).
- **Triaged** by three subagents that wrote neither the page nor a review. Of Astra's 23: 18 valid, 4 valid in part, 1 out of scope. Neon's 29 held 98 separate claims: 63 valid, 10 valid in part, 21 true and trivial, 3 invalid, 1 out of scope. No resolution needed the maintainer's decision. One was marked for telling them: that this file records no approval of the `AGENTS.md` block for build tickets. That finding read this file only. The approved plan does say there would be such a block, so the page says again that they approved one and not its wording.
- **Applied** by a fourth subagent to a copy of the page. The planning session then read every scenario step as merged and the changes to each source file, with the timeline's drawing left out and long lines cut short, looked at 8 of the renders, and made seven more corrections of its own.
- **The worst faults it found, all on the page and all corrected there:** the burst scenario pushed a file from a run that had ended, added two tables' counters into one, and gave the first run's exact balance for the second run, whose check is a bound (ticket 40's hand-back); "the push line" was drawn as one line of files, where the plan has claims taking turns with the oldest file of each; four parts of the build figure named the wrong first ticket; a failed push was attributed to `LogOnset`; the scenarios were called the done-check cases, where each is one small path through its case; and the page said the maintainer had approved an `AGENTS.md` block that no record shows them approving.
- **Not reviewed again:** the page after the fixes. No second round was run. The light theme of the corrected page was not looked at.

Faults the review found outside the page. None was corrected when this was written, because each touches text the maintainer approved as a list. All four were then put to the maintainer and corrected on their answer: see the next section.

- **Ticket 13 and `plan.json` say the parent claims a killed task's folder "at once"** ("What to build", and the criterion "as soon as the task is dead"). The adopted rule is a look at the start and every 5 seconds. What is free at once is the claim.
- **Ticket 21's title, "Answers that come too late", is wider than the ticket** since the three late push answers moved to ticket 16 on 2026-12-18.
- **The note on how many warnings the client logs is in no ticket.** A worker meets it only here.
- **Ticket 03 asks for the core "behind one lock" and names no wait.** It is one of the first two tickets that can start, and the maintainer's question on the lock is open. A worker meets that question only here too.

## The maintainer's answers on the lock, closed files, ticket wording and PR 68, 2026-12-18 10:55 UTC

Before the dialog, Astra and Neon were each asked for advice on the two design questions, in separate copies: `reviews/advice-on-the-lock-and-closed-files-astra.md` and `reviews/advice-on-the-lock-and-closed-files-neon.md`. Both advised one lock around one state machine, and that the core picks the next file while the pusher is woken. Both read; neither measured anything. The reply above the dialog showed what each choice would leave in the tickets. Each answer is verbatim.

- "How should the core's memory (the row queue, the counters, what it knows of each file) be shared between threads? You asked why there is a lock at all. This is decided before ticket 03, which builds the core. Astra and Neon both advise one lock; nothing has been measured." The options were "One lock (Recommended)", "Several locks", "One owner thread" and "Hold ticket 03". Answer, typed: "Hold until ticket 03. I want to dig into this and consider lock free solutions or at least a solution that keeps the lock out of the critical path. That said we do want to keep the mvp as simple as reasonable"
- "How should a closed DuckDB file reach the pusher? You proposed a second queue that the pusher pulls from. This is built in ticket 10. Astra and Neon both advise that the core picks the next file and the pusher is woken when a file is sealed; nothing has been measured." Answer: "Core picks, pusher woken (Recommended)".
- "The review found three wording faults in ticket text you approved as a list. Which should I correct? None changes a rule or what blocks what." Answer, all three: "Ticket 13: not 'at once'", "Ticket 21: narrower title", "Warning note in 4 tickets".
- "PR #68 (the build plan) fails every Linux CI job at setup, because the lockfile I made pins nodejs 12.4.0 for linux-64. Two local commits are also unpushed, plus whatever this dialog changes. What should I do?" Answer: "Fix CI and push (Recommended)". The option read: "Add a floor for nodejs in pyproject.toml with its reason, run 'just lock' (reaches the network), run 'just check', commit, and push plan/client-mvp-build to origin so PR #68 reruns. I report the CI result."

### What the answers changed

- **Ticket 03 waits on the maintainer's choice of how the core's memory is shared.** Its external precondition says so, and its first "Check first" item gives their words and tells the worker to bring the courses: one lock, several locks, one thread that owns the state, and a write that takes no lock. The ticket's "behind one lock" stays as the plan's working shape and changes with their answer. Tickets 04 onward wait behind ticket 03 as before. The advisers did not weigh a write that takes no lock: nobody had asked for it then.
- **The core picks the next file, and the pusher is woken** (ticket 10: one criterion, one test and one point to know; `plan.json`, `runtime.handover`). The plan had said only that the pusher wakes for its retry wait. No rule moved. A queue that the data writer fills was the maintainer's own proposal and is not built.
- **Ticket 13 no longer says the parent claims a killed task's folder "at once".** The claim is free at once, and the parent claims the folder on its next look.
- **Ticket 21 is now "An opening or a delete still running when a run is cut off".** Its file is renamed to match, and ticket 23 names it so. What it delivers, its rules and what blocks it are unchanged.
- **Tickets 06, 16, 19 and 20 each tell their worker to raise the note on warnings** with the maintainer before building what the ticket logs. Tickets 06 and 19 gained a "Check first" section for it.
- **The lockfile.** The lock made on this branch held `nodejs` 12.4.0 for `linux-64` (26.13.1 for `osx-arm64`), brought in by pyright, and `just install-hooks` could not prepare the markdownlint hook with it, so every Linux job of PR 68 failed at setup. The local gate had only ever run on macOS. The manifest now gives `nodejs` a floor, with its reason.

## The rules the planning keeps to

- **No product code.** Not in the crates, not in the Python package, not in `_transectpy.pyi`. The API proposal under `api/` is a proposal: nothing imports it, and no gate compares it with the built module.
- **A requirement tweak is never an edit.** The maintainer allowed "making tweaks to our requirements were needed / acceptable". Inside decision 0013's "Left to the build", and inside its rule for Derived statements, the plan chooses and says so. Anything that touches an adopted rule or one of the maintainer's answers is a named proposal, put in a dialog: what changes, what it saves, what it costs.
- **Every technical claim is labelled measured or read,** with its source. A claim about another system gives its authors' stated reason, and says whether it fits here. `.scratch/client-spec/CONTEXT.md`, "Citing a comparable", is the rule.
- **Decisions go to the maintainer in a dialog,** after a visual report. The maintainer is a Python engineer and a visual reader: a report shows diagrams and code in use before prose.
- **Nothing leaves the worktree** without the maintainer's authorisation for that action: no push, pull request, tag or merge.
- **An open question stays open.** Where decision 0013 adopts an "Until decided" behaviour, the plan builds that behaviour and does not treat it as the answer.

## What is in this folder

| Path | Holds |
| --- | --- |
| `CONTEXT.md` | This file. |
| `api/` | The Python API proposal that decision 0013, "Names", asks for: the stub of the whole public surface, scenes that use it as the first application would, and tests written against it. Checked by mypy, pyright and `ty`. |
| `research/` | One file for each research sweep, and what the planning session checked itself. |
| `plan/` | The plan as data, `plan.json`: seven parts, 40 components, 12 slices and the 23 tickets, with every adopted rule placed once in each. `check_plan.py` fails if anything is unplaced or placed twice, or if a test's ticket does not wait for the ticket that builds a fixture the test takes; `just build-plan` runs it. |
| `reviews/` | One file for each round of review of the plan and its tickets: every finding, its verdict, its resolution and the model that reviewed. Also the advice Astra and Neon gave on 2026-12-18 on the core's lock and on closed files, one file each. |
| `issues/` | The 23 build tickets, numbered so that each is blocked only by earlier ones. A build ticket delivers product code inside decision 0013 and nothing outside it. |

## What the plan reuses

- The measurements of tickets 34 and 45, under `.scratch/client-spec/research/`. They are not run again.
- The hand-backs of tickets 38 to 43 and 45, which decision 0013 adopts by reference. The record's own rule says how to read them: the specification wins over a hand-back, and between two hand-backs the later one wins. They were answered in this order: 38, 39, 40, 43, 45, 41, 42.
- `.scratch/prototype-confluence/transectpy_sketch.py`, for the shape of the Python API only. Its strawman answers are not decisions.
