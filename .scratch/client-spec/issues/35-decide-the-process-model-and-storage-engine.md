# 35: Decide the process model and the storage engine

**Status:** waiting on tickets 34 and 36

**Blocked by:** ticket 34, whose measurements are put to the maintainer, and ticket 36, which edits the same specification first.

**Recommended agent:** Claude Code, Fable 5.2 (`claude-fable-5-2`), high effort. It needs `AskUserQuestion`.

**What to build:** The maintainer decides how a parent and its subprocess tasks share Transect, what happens to rows when a process ends, and which engine stores them. The specification carries the answers as rules. The engine and the layout are decided together because each limits the other.

**Questions it owns:**

- Open question 1: who keeps the data writer alive with more than one process.
- Open question 6: what establish does with databases a previous run left.
- Open question 8: the size limit on the local databases, and its configuration.
- Open question 17: whether the one-process rule holds per container.
- Open question 26: the wait at the end of establish.
- Open question 35: whether a production establish may name no location, and a fake one may name one. Its "Until decided" behaviour is put for acceptance once item 4 is answered.
- Ticket 03's subject: whether the end may also wait for the queues. Ticket 03 was deferred, to be revisited if collection became a push. It has.
- With no number today: whether a subprocess is a forked child; which process pushes; and the storage engine and on-disk format.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets", for the maintainer's answers and how questions are put.
- `research/34-measure-the-storage-candidates.md`.
- Tickets 03 and 08, ticket 11's answers 13a and 13b, and ticket 36's hand-back, for what the MVP supports and what it settled.
- `research/17-platform-facts.md` (P10, P11), `research/12-hand-over-confirmation-and-purge.md` (open question 8), `research/16-client-shape-and-failure-posture.md` (G1 to G7 and D1 to D4), and `research/27-a-bundled-duckdb-isolated-from-the-hosts.md` (sections 4 and 8, and section 2.2 if ticket 36 put Rust hosts in the MVP).
- Decision 0007, on platforms.

**What to put to the maintainer, in this order:**

1. **Facts about the first application.** Ticket 34 asked how many tasks run at once, how long they last, how many rows they write and whether the application uses DuckDB itself: carry those answers from its research file. Ask the rest: how long a task's exit may be delayed, what kills a task, whether it runs in a container, and whether the disk outlives the parent.
2. **Layout and engine together.** Compare at least these layouts, each with the engines ticket 34 measured:
   - each process has its own location and pushes its own rows;
   - each process has its own location, and the parent pushes what finished tasks left;
   - one shared owner, the parent, receives rows from the tasks and alone stores and pushes them.

   For each, say who owns the queue, the data writer, the location and the push. Say what happens to rows when a task exits, when a task is killed, and when the parent dies first and is started again. Say where each loss is counted and who can read that count after a task has gone. Say whether a write still never fails and never blocks, and how the layout answers open questions 1 and 17.
   - For the engine, also say what it does to decision 0007's six targets: research 27 reports that DuckDB has deprecated x86_64 macOS and publishes no musl wheel. Say too what a stored row survives at the settings ticket 34 measured, the process being killed or also the machine losing power, and what that costs a short task. `KilledProcessLosesUncounted` says what is lost before a row is stored, and not what a stored row survives.
3. **What counts as a forked child.** The specification says a process "made by forking one in which a confluence existed", "Fixed for the life of the process". Starting a subprocess can fork first, so the words can be read to refuse a task. In ticket 11 the maintainer chose "Confirm as written", which left this unsaid. Put the exact new wording.
4. **How a task gets its location.** Who names it, and what keeps two tasks from being given the same one. Then put open question 35: its "Until decided" behaviour refuses a production establish that names no location, so the maintainer accepts it for the MVP or changes it to fit the answer.
5. **The end of establish.** The limit on the wait for the batch in hand; what becomes of an unfinished batch, the run, the data writer and the claim; and whether the end also waits for the queues, by default or by choice. "Nothing waits for the queues" was settled for long-lived hosts. Short tasks are a changed fact, and a reason to ask again. Include a process stopped by `SIGTERM`, where a Python `with` block does not end by default. Ticket 37 decides whether the end also tries a push, within this limit: say so when the limit is put.
6. **Leftovers and the size limit.** What finds, pushes and deletes a finished or killed task's database, and what happens to one that cannot be opened. Whether the limit is per location or for all of them together, its default, and what it measures when deleting rows does not shrink a file. What a failed purge does: ticket 11 found no rule for it.

**Carry without asking again:** the maintainer's answer on keyed state across processes (`CONTEXT.md`). The client promises no order between processes. The user models their usage so that ordering between processes does not matter: for example, a parent that marks a task "queued" also marks it "done". State tables should not be used for a status that several processes write.

Carry ticket 36's answers too. If the layout or the engine chosen here cannot keep one of them, such as how a row's size is measured or a value it says fits a column, put that one to the maintainer again and record the later answer.

**What the specification must hold afterwards:** rules, not only "Settled" text, for the layout, the end of establish, leftovers, and removal at the size limit. Scope, Excludes and `OneWriterProcessPerInstance` must agree with them. The leftover rules say which process, if any, may push and purge a run whose process has gone. The push itself gets its rules in ticket 37. The on-disk form stays private, so the engine is recorded in this ticket's hand-back, and ticket 39 puts it in the decision record.

**Out of scope:** when a push happens, its format and its retries (ticket 37); support for forked workers (ticket 08); any dependency or code.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the answers are recorded and before the specification changes, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. Trace a task that exits, one that is killed, a parent that dies first, and a restart. Is any stored row left with no process to push it? Is any row lost uncounted while its process lives, or counted twice?
2. Can a subprocess task establish under the new wording, and is a forked child still refused?
3. Can the end of establish take longer than its stated limit?
4. Can the databases of many short tasks together grow without limit?
5. Does every change match a recorded answer, and is anything filled in marked "Derived"?

**Acceptance criteria:**

- [ ] Every owned question is answered by the maintainer, verbatim in the hand-back, with the layouts compared on ticket 34's results
- [ ] The rules model each answer, and no owned question is left half-settled
- [ ] The wording separates a subprocess from a forked child
- [ ] The hand-back names the engine, how it is linked, the reason, and any target in decision 0007 it puts at risk
- [ ] The glossary, the count of open questions and every comment that cites a removed question are updated
- [ ] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [ ] Neon and Astra both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] No code and no dependency is added
