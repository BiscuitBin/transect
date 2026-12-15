# 41: Review the specification for the MVP

**Status:** handed back on 2026-12-13 (UTC): the maintainer's answers recorded and carried into the specification, reviewed in two rounds at the first key moment and three at the second, no code; on 2026-12-14 the new Derived statements were sorted, and all of them deferred to ticket 42; not pushed

**Blocked by:** tickets 38, 39, 40, 43 and 45, and through them 34 to 37 and 44. The maintainer requires this ticket: it is not skipped because those tickets reviewed their own changes.

**Recommended agent:** Claude Code, Fable 5.2 (`claude-fable-5-2`), high effort, in a fresh session that did not work tickets 38 to 40, 43 or 45. It needs `AskUserQuestion`.

**What to build:** A specification that is fully up to date and contains everything it should. The ticket checks `docs/specs/transect-client.allium` against everything the maintainer has answered, fixes what those answers already settle, and brings every other gap to the maintainer. It is a check: tickets 38 to 40, 43 and 45 carry their own answers.

**Questions it owns:** none. If it finds that a question blocking the MVP is still open, it puts that question to the maintainer and carries the answer.

**Check the specification against:**

- every answer by the maintainer recorded in a ticket, above all 01, 02, 11 to 20, 25, 26, 31, 32, 38 to 40, 43 and 45, with later answers replacing earlier ones;
- `CONTEXT.md`: the standing guidance, the dated notes, the pre-MVP answers and the worked hand-over examples;
- the decision records, the glossary and the open-decisions register;
- ticket 39's comparison, where a rule assumes something about the engine.

**Look for:**

- statements that are missing, stale or contradict each other, including the header, Scope, Includes, Excludes, Vocabulary and comments;
- answers marked "Settled" that the rules do not model;
- MVP behaviour with no rule, and a rule whose guards can never all hold;
- "Derived" statements the MVP depends on, which are put to the maintainer;
- "Until decided" text the maintainer has neither accepted nor deferred.

**Trace the first application end to end.** At each step, name the rule that fires, the state it leaves and the counter it moves:

1. The parent starts, declares its tables and establishes.
2. The parent writes rows and starts several tasks as subprocesses.
3. The tasks establish, write and exit normally.
4. One task is killed while rows it wrote are queued, in hand and stored, in whichever process ticket 39's layout keeps them.
5. The receiver goes down while rows keep arriving, until the size limit is reached.
6. The receiver returns, rows are pushed, one confirmation is lost, and the rows are sent again.
7. The parent stops, then starts again and finds whatever was left. Then the same with the parent killed while tasks are still running.

A step with no rule is a gap. So is a row whose fate the trace cannot state.

**How to fix what it finds:** Where a recorded answer settles the point, change the specification with the `tend` skill and cite the answer in the hand-back. Put everything else to the maintainer, as `CONTEXT.md` says under "The pre-MVP tickets". Never settle a gap by choosing the likelier reading.

Run `just check-specs` and `just analyse-specs`. A pass is not proof of meaning: the checker is lenient, and the handbook lists what it does not see. Read every rule the trace uses.

**Out of scope:** new features; reopening an answer because another design looks better; questions the maintainer has deferred until after the MVP; code.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the list of gaps and the trace are written and before anything is fixed, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. At the first, ask each reviewer to trace the application for itself before it reads the author's trace. Questions to put to them:

1. Which recorded answer is missing from the specification, or contradicted by it?
2. Which step of the trace has no rule, two rules that both fire, or a guard that cannot hold?
3. Is any row lost uncounted while its process lives, counted twice, or stored and never pushed?
4. Did any fix settle something the maintainer did not answer?
5. What would a developer building the MVP still have to guess?

**Acceptance criteria:**

- [x] The hand-back has a table of every recorded answer that bears on the client, where the specification holds it, or the later answer that replaced it
- [x] The hand-back has the full trace, with a rule for each step
- [x] Every gap is fixed from a recorded answer, or put to the maintainer and carried
- [ ] No "Settled" answer the MVP needs is left unmodelled, and no "Derived" statement it depends on is left unconfirmed
  - Met for "Settled" answers. Met for "Derived" statements only as far as the maintainer chose, "Only the risky ones": the rest stay marked and unconfirmed ("Points to know"). For the statements this ticket added, the maintainer chose to see only those that cannot wait for later tickets. None was found that cannot, so all are deferred to ticket 42, still marked
- [x] The glossary, the handbook's count of open questions and the register agree with the specification. The register's two Product entries stay: ticket 42's record closes them
- [x] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [x] Neon and Astra both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] No code is added

## Hand-back

### The questions and the maintainer's answers, verbatim

Every question was put through Claude Code's question dialog, except the last choice below, which the orchestrating session put. The times are when the answers came back. The bold name is the dialog's own short heading, and the rest of this file uses it. An option marked "(Recommended)" was recommended by this ticket's agent.

#### Dialog answered 2026-12-12 00:56 UTC

**Failed store.** DuckDB can report an error for a batch and then refuse all work until its file is closed and opened again. I measured this with DuckDB 2.0.1 by making its own checkpoint fail; an ordinary failed statement did not cause it. Today the specification keeps using the same file. Every later batch would then be lost too, for up to 6 minutes, or until the run ends if the file holds no stored row yet. Ticket 20 settled that the failed batch is dropped and the data writer carries on, but not which file it uses. The MVP needs an answer. After a failed store, what should happen to the open file?

- Answer: "If we go with option will we still attempt to publish the old file(s)? And is there a limit on the number of files? e.g. imagine a  degenerate case where after every single batch, the next batch fails. And so we end up with a file per batch."
- The options put: "New file every time (Recommended)"; "New file if unusable"; "Keep the file". The answer was typed.

**Unsure batch.** When DuckDB reports an error for a batch, its rows may still have reached the disk. I measured both cases, with the same forced checkpoint failure: an 8 KB batch was in the file after reopening, and batches of 160 KB and 800 KB were not. Only the wording of DuckDB's message tells the two apart. Today the specification counts the rows as lost and assumes they are not in the file. The MVP needs an answer. How should such a batch be counted?

- Answer: "Lost, may be delivered (Recommended)"
- The option's description: Leaves: "A batch whose store reported an error is counted once, as lost_store_failed. If it reached the disk all the same, it may still be delivered." You chose the same for a write stuck at shutdown. The count can be too high, never too low. Astra and Neon both advised this.

**Stuck delete.** The client deletes a file with undelivered rows in two cases: at a disk limit, and after the receiver refuses it. If the disk is stuck while a run ends, the block returns after 2 seconds with the delete unfinished. If the delete then goes through, the rows are gone and no counter shows it. Nobody has measured how often this happens; it needs a disk that hangs. The two reviewers advised different answers. The MVP needs one. Who should count those rows?

- Answer: "/show-me to help me better understand the situation and the suggestions."
- The options put: "Count at the limit (Recommended)"; "Accept the gap"; "Count before deleting". The answer was typed.

**Derived.** The specification still marks about 75 statements "Derived": an agent filled them in and you have not confirmed them. This ticket asks that you see each one the MVP depends on. Any that can lose rows, refuses a setting or departs from an earlier answer gets a question of its own, whichever way you choose. How would you like to go through the rest?

- Answer: "Only the risky ones"
- The option's description: You see only those that get a question of their own. The rest keep their "Derived" marker, and the hand-back records that this ticket's acceptance line on them is not met.

*Correction, 2026-12-14.* "About 75 statements" was wrong, and no count made for this ticket gives that number. At `0902c4d`, 235 lines of the specification carried the marker. The first key moment's triage put those lines in 85 of the 103 rows of its map, counted by script; its other 18 rows hold statements that a ticket marked Derived and the specification does not. Each row is one statement or a few on one subject: a statement often spans several lines or is repeated in a rule's comment and in a guarantee, and one line can carry two. So the marked lines held at least 85 statements. At `121a2b8`, 215 lines carry the marker. They were not grouped again, so no count of statements is given for them. The maintainer has seen the corrected figure, and the question is not put again.

#### Dialog answered 2026-12-12 02:09 UTC

**Failed store.** Your questions first. Yes, the old files are still pushed, like any other file. No, nothing limits how many there are, only their total size: 100 MiB for each run, after which the oldest file goes and its rows count as lost. I measured your worst case: a file for one batch of 100 rows takes about 10 ms and 0.5 MiB, so a run would reach its limit at about 200 such files.

I then found a better option, so my recommendation has changed. Measured with DuckDB 2.0.1: when the system refused a write, as a full disk would, the batch failed but the same file worked again afterwards, with every stored row in it. When DuckDB's own checkpoint failed, the file became unusable, and even "select 1" failed. So a trivial query tells the two apart without reading an error message. Read in DuckDB's source, not measured: that checkpoint starts only when a file's log passes 16 MiB, so it should not follow every batch.

After a failed store, what should happen to the open file?

- Answer: "New file if unusable (Recommended)"
- The option's description: Leaves: "After a failed store the data writer runs a trivial query on the open file. If it works, the file stays in use. If it fails, the file is closed, recovered and pushed like any other, and the next batch goes into a new file." A full disk then makes no extra files. It costs one small query after each failure.

**Stuck delete.** What happens when a run ends while it is deleting a file the receiver never took (it is over a disk limit, or the receiver refused it):

```text
Normal disk
  0 s  block ends; file 7 deleted, its 300 rows counted as lost
       block returns
```

```text
Disk hangs
  0 s  block ends; delete of file 7 starts and hangs
  2 s  block returns, totals logged
  5 s  disk wakes: the delete goes through (A) or fails (B)
```

In A the 300 rows are gone. In B they are still on disk and may be delivered by a later run. It is rare, and in your first application the process exits soon after, so the only place it would show is the totals in the log. The MVP still needs an answer. Who should count those rows?

- Answer: "Count at 2 s (Recommended)"
- The option's description: Leaves: "At the shutdown limit, the rows of an undelivered file whose delete has not returned are counted as lost." A: counted, correct. B: counted, but may be delivered. It matches your answer for a stuck write, and no loss is missed. The rules gain a delete that is in progress. Neon advised this.

**Repeat check.** The client sends a file again when an answer got lost, so a receiver may get a file it already holds. Ticket 45 settled the answers: 200 for the same bytes, 422 for different bytes, 500 for broken contents. It did not settle which check comes first. That matters if a receiver becomes stricter and would now call a file it already stored broken. This binds the test receiver and the real collector. Which comes first?

- Answer: "Repeat first (Recommended)"
- The option's description: Leaves: "A receiver first checks the format version (415), then whether it has stored this run id and file number: 200 for the same bytes, 422 for others. It checks the contents (500) only for a file it has not stored." A file it holds is always confirmed, so the client can delete it. A stored file later found broken is not reported to the client. Ticket 45 proposed this.

**Swept files.** The parent pushes the files that finished or killed tasks left behind. Each establish is given its own endpoint, the receiver's address, and nothing says which one is used when the task's and the parent's differ. A task's files do not hold its endpoint. If all your processes use one endpoint, both choices do the same. Where should a swept file go?

- Answer: "Sweeper's endpoint (Recommended)"
- The option's description: Leaves: "A swept file is pushed to the sweeping run's endpoint." Nothing more to store. Files left by a task that was given another receiver go to the parent's, and the documentation says so.

#### Dialog answered 2026-12-12 19:30 UTC

**New file.** The data writer needs a new file at the start, after it closes one, and after one becomes unusable. Opening it can fail, for example on a full disk. The specification says nothing for this case. Ticket 20 settled that a batch that cannot be stored is dropped at once, with no retry, but not what happens when there is no file to store it in. The two reviewers advised different answers. The MVP needs one. What should happen to the rows waiting for that file?

- Answer: "Drop the batch (Recommended)"
- The option's description: Leaves: "If a new file cannot be opened, the batch that needed it is dropped and counted as lost_store_failed, and the data writer shows as failing. The next batch tries again." It treats this like any other failed store: the loss shows at once, memory stays free and no task waits at its end. Even a short disk fault costs rows. Neon advised this.

**Own file.** You settled that when the parent finds a leftover file it cannot open, it logs it, counts it and deletes it. Ticket 39 then applied the same to a running process's own closed files, without asking you. The risk: one failed attempt is enough, so a passing fault, such as too many open files, loses the whole file: up to about 25 MiB of rows. It is rare, since a run reopens its own file only after a failed close or when its data writer died, and otherwise only reads it to push it. The MVP needs an answer. What should a run do with its own closed file that it cannot open or read?

- Answer: "Same as a leftover (Recommended)"
- The option's description: Leaves the text as it is: "A run logs, counts and deletes its own closed file if it cannot open it, and counts its rows as lost." One rule for every file, and the disk is freed. A passing fault loses the file.

**Found again.** A file could not be opened, so the run logged and counted it, but deleting it failed too. A later run then finds the file, and this time it opens. Today the specification treats such a file as unreadable for good, but nothing on disk says so, so a real client could not follow that. What should the later run do?

- Answer: "Judge it afresh (Recommended)"
- The option's description: Leaves: "Each run judges a file for itself. One that an earlier run could not open is pushed if it now opens." Good rows are delivered, though the earlier run counted them as lost. Nothing is added on disk. You accepted the same overlap for a write stuck at shutdown.

**Dead writer.** The data writer is the thread that stores rows. If an unexpected fault kills it, storing stops for the rest of the run. In ticket 11 you confirmed "nothing is purged once the data writer has stopped", when the writer itself did the purging. Pushing now has its own thread, and ticket 39 changed the text to say that pushing, deleting and sweeping go on. You were not asked. What should go on after the data writer dies?

- Answer: "All of it (Recommended)"
- The option's description: Leaves the text as it is: "Pushing, deleting and sweeping go on after the data writer has died." Rows already stored are delivered, and the parent still picks up what finished tasks left. The process has had a fault nobody planned for, and goes on opening files.

#### Dialog answered 2026-12-12 20:08 UTC

**Task's end.** You chose that a task makes no final push "so tasks exit quickly even when the receiver is down". A push that had already started may still be running when the task's block ends. Today the block does not wait for it, or for a file the run is just opening to recover. That departs from what you said in ticket 11: "We do still want to follow, in the general case, the ideals of structured concurrency". You were not asked about this case. The MVP needs an answer. When the block ends, should it wait for a push already running?

- Answer: "No wait (Recommended)"
- The option's description: Leaves: "Without a final push, the block waits for neither a push nor an opening already running. This is an exception to structured concurrency, like the 2-second limit." The task exits at once. The parent pushes the file again, and the receiver recognises the repeat. If the process lives on, a push may run for up to 30 more seconds and holds up that process's other pushes.

**Root limit.** You settled two disk limits: 100 MiB for each run, and 1,000 MiB for the whole folder. Over the second, the parent deletes leftover files that no running process holds. It was never said whether the files of running processes count towards the 1,000 MiB. They can never be deleted for it. Should they count?

- Answer: "Count all files (Recommended)"
- The option's description: Leaves the text as it is: "Live runs' bytes count towards the root total, but a sweeping run never deletes a live run's files." The disk stays near 1,000 MiB, which matches a container with one allowance. When the receiver is down and your parent and 8 tasks each reach 100 MiB, leftovers have only 100 MiB, and the oldest go sooner.

**Oldest busy.** You settled that at a disk limit the oldest file goes first. Sometimes it cannot: it is being pushed or opened at that moment, or deleting it failed. Today the next oldest goes in its place, so newer rows can be lost before older ones. What should happen?

- Answer: "Take the next oldest (Recommended)"
- The option's description: Leaves the text as it is: "A file being pushed or opened, or one that could not be deleted, is passed over for the next oldest and tried again later." The limit holds in both cases. While deletes of one file keep failing, undelivered files go and that file stays.

**Open file.** At its 100 MiB limit a run deletes its oldest closed file. If it has no closed file it can delete, today it closes the file it is writing, and deletes that too if it is still over the limit. Its newest rows are then lost. With the default sizes this needs about 75 MiB of files that cannot be deleted, or a setting that lets one file grow past 100 MiB. Should the limit win here?

- Answer: "Option 1, but it must attempt to push the file first."
- The options put: "The limit wins (Recommended)"; "Keep the open file". The answer was typed.

#### Dialog answered 2026-12-12 20:15 UTC

**Push first.** You answered that the disk limit wins, "but it must attempt to push the file first". One detail is left, because pushes normally take turns. After a failed push the process waits up to 60 seconds, and a run's files go oldest first. If the receiver is down and an older file cannot be deleted, an ordinary turn may never come, and the disk would grow meanwhile. Which attempt should this file get?

- Answer: "Its ordinary turn"
- The option's description: Leaves: "A file closed because of the disk limit is deleted only after its first push attempt, which takes its ordinary turn." Nothing special about the push. While the receiver is down and older files wait first, the disk can grow past the limit with no bound.

**Refused file.** You settled that when the receiver refuses a file, "its rows are counted as lost and logged, and the next file goes". Today both happen when the file is deleted, normally at once. If the run ends first, or the delete fails, nothing in the log or the counters says the file was refused. When should the warning and the count happen?

- Answer: "Log now, count on delete (Recommended)"
- The option's description: Leaves: "The warning, with the receiver's reason, is logged when the refusal arrives. The rows are counted as lost when the file is deleted." A refusal is never silent, and rows still on disk are not counted as lost. If the file survives, a later run pushes it again and can log a second refusal.

**Queue bytes.** The queue holds 10,000 rows or 64 MiB, whichever comes first. You settled what happens at the row limit: the table with the most queued rows loses its oldest one, and if that is the writing table, the new row is refused. For the byte limit you have not been asked. What should happen when a new row would pass 64 MiB?

- Answer: "Same rule, in bytes (Recommended)"
- The option's description: Leaves the text as it is: "The table with the most queued bytes loses its oldest rows until the new row fits. If that is the writing table, the new row is refused." No table can shut out the others. One 256 KiB row can push out many small ones. Start-up then refuses a byte limit below twice the largest row.

**Wrong call.** Python code can call a write wrongly: the first argument is not a table, a row is not a dict, or a table gets the wrong number of dicts (a keyed table takes two, others one). You chose that nothing raises at run time for a row that does not fit. These calls were not part of that question. A type checker finds most of them. What should such a write do?

- Answer: "Count, do not raise (Recommended)"
- The option's description: Leaves: "A write called wrongly does not raise. It is dropped and counted, as discarded_foreign_table if the first argument is not a table, and otherwise as rejected_invalid." A write then never raises except through a closed handle. The mistake shows only in a counter, and Python itself still raises for an unknown keyword.

#### Dialog answered 2026-12-12 20:39 UTC

**Tenant shape.** A tenant is a dict from level name to text. You settled that a level value that is not text, such as 42, refuses the row if its table would use that level. You have not been asked about a key that is not text, such as {1: "x", "org": "acme"}, or a tenant that is no dict at all, such as tenant=123. Today both refuse the row on a table with tenants, even when every level the table needs is there. What should happen?

- Answer: "Ignore the bad key (Recommended)"
- The option's description: Leaves: "A key that is not text is an extra level: it is left out, and counted in tenant_dropped if the write itself named it. A tenant that is not a dict refuses the row." The example above is stored for acme. This follows your own answer, since no table can use such a key. One more rule changes.

**Finer times.** Timestamp columns hold microseconds. A plain Python datetime holds nothing finer, but pandas.Timestamp counts as a datetime and can hold nanoseconds (measured with pandas 2.2.3). You chose that any datetime with a time zone fits and "is stored as the exact moment it names". What should happen to the digits below a microsecond?

- Answer: "I guess option 1. Why did we go with microsecond?"
- The options put: "Cut them off (Recommended)"; "Round them"; "Only plain datetime". The answer was typed.

**Closed handle.** In Python, a write through a handle whose block has ended raises ClientClosedError, as you settled. You were not asked about a host that never establishes. In ticket 11 you said such a host has "turned off" the client, and its writes are dropped quietly. Today the error is raised there too. Should it be?

- Answer: "Raise there too (Recommended)"
- The option's description: Leaves the text as it is: "It raises whether or not a run is in force." The mistake shows in any test, with or without a run. A host that has turned the client off can still get this one exception.

**Changed table.** The specification says two things. "The client enforces nothing about a definition that changed between runs." And: declaring a table again on the same confluence with any difference is refused, whichever run it happens in. In ticket 15 you chose to decide this together with open question 6. Ticket 39 closed that question without putting this one. Your first application starts each task as a new process, so it should not meet this, but the two sentences contradict each other for a process that establishes twice. Which should hold?

- Answer: "Refuse it (Recommended)"
- The option's description: Leaves: "A confluence keeps each table's definition for as long as it lives, and refuses a different one. The client enforces nothing about a definition that changed between processes." No rule changes, only the sentence. A long-lived process must restart to change a table.

#### Dialog answered 2026-12-12 20:52 UTC

**Microseconds.** You asked why times are in microseconds. No strong reason is on record: the agent proposed it during the elicitation, ticket 01 kept it and said its evidence was weak, and ticket 45 kept it when you chose TIMESTAMPTZ. The reasons I can give: it is all that Python's datetime holds; it is the precision of DuckDB's ordinary TIMESTAMPTZ; and by ticket 44's research, Iceberg's timestamptz stores the same precision, so nothing is lost there. DuckDB 2.0.1 also has TIMESTAMPTZ_NS, for nanoseconds (checked here). Your first application writes from Python. Should it stay microseconds?

- Answer: "Keep microseconds (Recommended)"
- The option's description: Leaves: "Times are stored in microseconds. A time finer than that fits, and what is finer is cut off." It matches Python and needs no change to the file's layout. Nanoseconds from a pandas.Timestamp or a later Rust host are lost.

**Refusals.** These stop a start-up or a declaration with an error. An agent filled them in, and you have not been asked. They are listed together because each catches a plain mistake early:

1. A time or a size setting of zero or less, a largest row of zero included.
2. A longest retry wait that is shorter than the first one.
3. An endpoint address with a user name, a query or a fragment in it.
4. A producer or component text that is empty, longer than 255 bytes, or holds an ASCII control character.
5. A parent run id that does not have the form of a run id.
6. A tenant Scope with a field that is not a plain str, such as str | None.
7. Declaring a table again when only its component differs, such as a library's new version in the same process.
8. A table without a name, or one without tenants that still lists tenant levels.

Do you confirm them?

- Answer: "Confirm all (Recommended)"
- The option's description: Leaves the eight as they are, without their "Derived" marker. Each is easy to relax later, while adding one later could break a program that runs today.

**Snapshot.** The diagnostics snapshot shows how many rows are queued and the limit of 10,000 rows. It does not show the queue's bytes or its 64 MiB limit. With the largest rows, the queue is full at 256 rows, and the snapshot then reads 256 of 10,000. Should it show the bytes too?

- Answer: "Show both (Recommended)"
- The option's description: Leaves: "The snapshot also shows the queue's bytes and its byte limit." An operator can see why rows are being dropped. It adds two figures.

**Small ones.** Six small behaviours, also filled in by an agent. Each can decide which row is lost or kept, or reads an earlier answer of yours in one way, but little hangs on them:

1. Over the root's limit, the files of the run that started first go first, even if another run has an older file.
2. A tenant value that is not valid UTF-8 counts as not text: the row is refused if its table uses that level.
3. An extra tenant level given as "" or None on a write is not counted as dropped, since both mean "missing".
4. A datetime whose time zone raises an error does not fit: the row is refused and the error goes no further.
5. Each process sends one file at a time, and that cannot be changed. I read your note "make it configurable" as the 30 seconds and the retry waits.
6. In the push line, a run that had nothing to send keeps its place, so its next file goes ahead of others once.

Do you confirm them?

- Answer: "for 6, is there any chance that could result in a delay or inefficiency?  We want to maximize throughput."
- The options put: "Confirm all (Recommended)"; "Change some". The answer was typed.

#### Dialog answered 2026-12-12 20:57 UTC

**Push line.** You asked whether keeping an idle run's place in the push line could cause a delay or waste throughput. No. The place only decides whose file goes next when several are waiting. A run with nothing to send never holds up the others, so the line never stands still while any file is ready, and the same number of files goes out either way. The only effect is order: after a quiet spell, the parent's own new file can go ahead of one leftover file. Which order do you want?

- Answer: "Keep the place (Recommended)"
- The option's description: Leaves: "A run keeps its place in the push line while it has nothing to push." Nothing extra to track.

**One push.** What can limit throughput is that each process sends one file at a time. It is in the option you chose in ticket 40 ("one push at a time in each process"), and you added "make it configurable", which I read as the times only. Each of your tasks pushes its own files, so up to nine processes send at once. Only the parent, when it clears what finished tasks left, sends one after another. I timed that roughly on this Mac, to a small local receiver that hashes, stores and opens each file: 8 ms for a 0.5 MiB file and 25 ms for a 23.5 MiB one, so about 125 small or 40 large files a second. A real network and collector will be slower; that is not measured. Should the number be a setting?

- Answer: "Always one (Recommended)"
- The option's description: Leaves the text as it is: "One push runs at a time in each process." It looks fast enough for the MVP, and it keeps the rules for order, waiting and the disk limits simple. It can become a setting later without changing the files or the request.

**Small ones.** Your question on the last list was about the push line. These are the other four from that list. Do you confirm them?

1. Over the root's limit, the files of the run that started first go first, even if another run has an older file.
2. A tenant value that is not valid UTF-8 counts as not text: the row is refused if its table uses that level.
3. An extra tenant level given as "" or None on a write is not counted as dropped, since both mean "missing".
4. A datetime whose time zone raises an error does not fit: the row is refused and the error goes no further.

- Answer: "Line 1 could unfairly penalize different tenants, it should be based off the age in the file. "
- The options put: "Confirm all (Recommended)"; "Change some". The answer was typed.

#### Dialog answered 2026-12-12 21:04 UTC

**File's age.** You answered that over the root's limit, leftover files should go by the age of the file, not by which run started first. I will write that. One detail: a file holds rows from up to 6 minutes, so its age needs one exact moment. You named only line 1 of that list, so I take the other three as confirmed: a tenant value that is not valid UTF-8 counts as not text; an extra level given as "" or None is not counted as dropped; and a datetime whose time zone raises an error refuses the row. Say so if not. Which moment is a file's age?

- Answer: "keep it as simple and fair as possible. Files should not need to be reopened. At the point that we are dealing with a queue of files to push they should already be ordered. wether it is pushing from the queue or sheding load from the queue things should simply be done in queue order."
- The options put: "Its oldest row (Recommended)"; "Its newest row". The answer was typed.

#### Dialog answered 2026-12-12 21:09 UTC

**Queue order.** You answered: "wether it is pushing from the queue or sheding load from the queue things should simply be done in queue order." Files already wait in an order for pushing: the runs take turns, and each run gives its oldest file. Nothing is read from a file for that. Deleting over the root's limit uses a different order today, by which run started first. I would make it use the push order. A single queue of files by age is the other way to read your answer, so please choose. (Live runs' files are never deleted for the root's limit, so there the order skips them.)

- Answer: "Turns, for both (Recommended)"
- The option's description: Leaves: "Over the root's limit, leftover files are deleted in the order they would be pushed: runs take turns, and each gives its oldest file. A deleted file uses a turn, like a push." No run, and so no tenant's task, loses more than its turn. One order to build. It keeps what you chose in ticket 43: one stuck file holds up only its own run, and "other runs keep pushing meanwhile".

**Open leftover.** You wrote "Files should not need to be reopened." Today the parent opens every leftover file once before it pushes it, even one the task closed cleanly: to count its rows, in case they are lost later, and to find a damaged file early. That takes about 7 ms for each file, large or small (measured on this Mac). Only a file that was never closed, after a kill, has to be opened to recover it. Should a cleanly closed leftover be opened?

- Answer: "Only if needed (Recommended)"
- The option's description: Leaves: "A leftover file is opened only to recover one that was not closed cleanly, or to count its rows just before it is deleted as lost. A cleanly closed file is pushed as it is." Fewer steps, and what your answer says. A file damaged after it was closed is found by the receiver instead, which answers 500: the file is retried, and its run's later files wait until a disk limit removes it.

#### Dialog answered 2026-12-13 03:11 UTC

**Three small.** A reviewer pointed out that I took three of the small ones as confirmed because you did not object. You never answered them yourself, so I ask once more. Each decides what happens to a row in a rare case:

1. A tenant value that is not valid UTF-8 text counts as not text, so the row is refused if its table uses that level.
2. An extra tenant level given as "" or None on a write is not counted as dropped, since both mean "missing". The row is kept either way.
3. A datetime whose time zone raises an error when asked for its offset does not fit: the row is refused and counted, and the error goes no further.

Do you confirm them?

- Answer: "Confirm all (Recommended)"
- The option's description: Leaves the three as they are, without their "Derived" marker. Each follows from an answer you gave: text only, "" and None mean missing, and nothing raises at run time.

#### Dialog answered 2026-12-13 07:07 UTC

**Empty file.** The extra review of ticket 41 found a rare case that no answer of yours covers. Each database file needs Transect's own tables, and nothing says when they are made. If they are made together with the first batch and that store fails badly, the file holds no rows and no tables. Normally the run recovers that file and deletes it. If the run ends before the delete, a later run pushes it, gets 500 every time, and the first run's later files wait behind it until the root's disk limit removes it. Their rows can then be lost: counted if that limit deletes them, uncounted if the disk goes with the container.

Measured with DuckDB 2.0.1: I could make such a file only by forcing DuckDB's checkpoint to fail. At its default settings, no first batch tried (up to about 7.9 MB) started a checkpoint. A really full disk was not tried.

It blocks nothing today, but it can lose rows, and the hand-back wrongly called it an accepted cost. In ticket 43 you settled that a file that keeps getting 500 waits for a disk limit, not that the client may leave such a file. What should the client do?

- Answer: "Make tables at opening (Recommended)"
- The option's description: Leaves: "Opening a file makes it and commits to it, in one transaction and before any batch, the layout's tables and the file's row in transect.file. If any of that fails, the opening has failed", so the batch is dropped and counted, as you chose for a file that cannot be opened. Such a file can then no longer hold up later ones. Costs one more commit per file; no difference was measured on this Mac (9.6 ms both ways). A process killed just before that commit still leaves a file without tables, but with no rows and nothing behind it; the build must recognise it.

#### Choice relayed by the orchestrator on 2026-12-14

After reading `121a2b8`, the maintainer answered a question the orchestrating session put, about the Derived statements this ticket added. That question and its options were not put here, so they are not recorded. The orchestrator relayed the choice verbatim:

- Answer: "Option 1, but only if they really can not wait until later tickets."
- What the orchestrator asked of this ticket with it: to pick out each new statement that can lose, refuse or misplace rows, as the dialog on "Derived" promised; to put to the maintainer only those that cannot wait until ticket 42 or the build; and to defer the rest to ticket 42, still marked.

### What the answers settle

| Dialog | Answer | Where the specification holds it, and what it replaces |
| --- | --- | --- |
| Failed store | "New file if unusable (Recommended)" | `DatabaseFile.in_doubt`, `KeepWorkingFile`, `CloseUnusableFile`, `TakeBatch`, `FailureCostsOneBatch` |
| Unsure batch | "Lost, may be delivered (Recommended)" | `FailBatch`, `FailAnotherBatch`, `LoseRowToStoreFailure`, `Row.landed_late`, `Row.is_displaced`, `LandedRowsKeepTheirLostStatus` |
| Stuck delete | "Count at 2 s (Recommended)" | `Claim.deleting_file`, `BeginDeletingFile`, `ShutdownLimitExpires`, `Run.shutdown_limit_counted`, `CountStuckDelete`, `IgnoreLateDelete`, `IgnoreLateDeleteFailure` |
| Derived | "Only the risky ones" | The Status header, and the handbook's account of the marker |
| Repeat check | "Repeat first (Recommended)" | `ThreeOutcomes`, `FailPush`'s comment. Settles what ticket 45 called a proposed reconciliation |
| Swept files | "Sweeper's endpoint (Recommended)" | `BeginPushFile`'s comment, `ConfirmFile`'s comment, `SweepingIsolation` |
| New file | "Drop the batch (Recommended)" | `DropBatchWithoutFile`, `FailureCostsOneBatch` |
| Own file | "Same as a leftover (Recommended)" | `MarkFileUnreadable`, `MarkClosedFileUnreadable` |
| Found again | "Judge it afresh (Recommended)" | `DatabaseFile.is_unreadable_for` in place of the field `readable`, `Row.is_on_disk`, `is_finished_for_run` |
| Dead writer | "All of it (Recommended)" | `PushingAndSweepingSurviveWriterDeath`, `DataWriterDiesUnexpectedly`'s comment. Replaces ticket 11, statement 30 |
| Task's end | "No wait (Recommended)" | `Run.ready_to_end`, `BoundedEndOfEstablish`, with the sentence on structured concurrency ticket 11 had kept |
| Root limit | "Count all files (Recommended)" | `root_size_on_disk`, `DiskLimits` |
| Oldest busy | "Take the next oldest (Recommended)" | `DatabaseFile.is_passed_over_by`, `DiskLimits` |
| Open file | "Option 1, but it must attempt to push the file first." | `CloseOpenFile`, `FailCloseOpenFile`, `DatabaseFile.awaits_push_attempt`, `Claim.is_next_at_limit`, `FailPush` |
| Push first | "Its ordinary turn" | The same: no rule lets that push skip the wait or the line |
| Refused file | "Log now, count on delete (Recommended)" | `RefuseFile`, `RefusedFileWarning`, `DeleteFinishedFile`. Ticket 40's preview had both at once |
| Queue bytes | "Same rule, in bytes (Recommended)" | `rows_to_evict`, `TableCounters.refused_when_full`, `CreateConfluence` (a byte limit of at least twice the largest row) |
| Wrong call | "Count, do not raise (Recommended)" | `NeverFailsNeverBlocks`, and the comment above the write rules |
| Tenant shape | "Ignore the bad key (Recommended)" | `SuppliedTenant.has_invalid_key`, `Table.tenant_is_invalid`, `Table.write_drops_tenant` |
| Finer times; Microseconds | "I guess option 1. Why did we go with microsecond?", then "Keep microseconds (Recommended)" | `fits`, timestamp. Open question 39 is removed |
| Closed handle | "Raise there too (Recommended)" | `DiscardWriteThroughClosedHandleInPython`, `NeverFailsNeverBlocks`, open question 37 |
| Changed table | "Refuse it (Recommended)" | `NothingAcrossProcesses`, which was `NothingAcrossRuns`; `DeclareTable`'s comment. Carries out ticket 15's "Decide with open Q6" |
| Refusals | "Confirm all (Recommended)" | `CreateConfluence`, `valid_endpoint`, `valid_identity_text`, `valid_uuid`, `TableDefinition`, `DeclareTable` |
| Snapshot | "Show both (Recommended)" | `RunDiagnostics` |
| Push line | "Keep the place (Recommended)" | `Claim.line_order`, `BeginPushFile`, `OnePushAndWaitPerProcess` |
| One push | "Always one (Recommended)" | `AtMostOnePushPerProcess`, unchanged |
| Small ones, 2 to 4; Three small | Typed an answer to line 1 only, so a later dialog asked for the rest: "Confirm all (Recommended)" | `SuppliedLevel`, `Table.write_drops_tenant`, `fits` |
| Small ones, 1; File's age; Queue order | "Turns, for both (Recommended)" | `Claim.is_first_leftover_in_line`, `DeleteSweptFileAtLimit`, `DiskLimits`. The order by run id is gone |
| Open leftover | "Only if needed (Recommended)" | `BeginOpenFile`, `BeginDeletingFile`, `is_ready_to_push_for`, `SweepingIsolation` |
| Empty file | "Make tables at opening (Recommended)" | `OpenDatabaseFile`'s comment, `VersionedFileLayout`. The sentence on such a file is gone from `SweepingIsolation` |
| The choice relayed on 2026-12-14 | "Option 1, but only if they really can not wait until later tickets." | Nothing changes in the specification. None of the new Derived statements must be settled before ticket 42, so none was asked, and each keeps its marker. They are listed as deferred under "Points to know" |

### Every recorded answer that bears on the client

In the first two columns a number such as 11-30 is the ticket and the answer's place in this table. "OQ" is an open question. A long answer is cut in the middle, at "...". The third part is this ticket's own table, above.

**Tickets 01, 02, 11 to 20, 25 and 26.**

| Answer | Asked | Answered | Where the specification holds it, or what replaced it |
| --- | --- | --- | --- |
| 01-1 | Clock monotonicity within a process vs ordering across processes | "In any case, within a process, we do want a monotonic clock so that within a process time never ... a single process that's a different story." | `Writing`, `ClockNeverMovesBackwards`, `HandOver`, `LatestValuePerKey` |
| 01-2 | Explicit TTL vs recording a last-seen timestamp on keyed state | "Instead of having an explicit lifetime (aka ttl), lets just record the "last_seen" timestamp (can ... else, maybe something more standard)." | `TableKind`, `Row`, `observed_time`, `Writing`, `KeyedEntriesAreOnlyReplaced` |
| 01-3 | Who stamps a row's time, and how application times are carried (OQ 11) | recorded summary: "Who stamps: A. The client stamps every accepted row from its own clock, and application code ... happened, is a column the table declares." | `ColumnType`, `AcceptRowByEvicting`, `AcceptRow`, `Writing`, `ApplicationWrites` |
| 01-4 | Name of the client-stamped row time field | recorded summary: "Name: observed_time, replacing client_time." | `Row`, `observed_time`, `oldest_observed_time`, `Run.oldest_queued_age`, `AcceptRowByEvicting` |
| 01-5 | Precision and epoch of the client's clock | recorded summary: "Precision and epoch: microseconds since the Unix epoch, UTC." | `Writing`, `ClockNeverMovesBackwards` |
| 01-6 | How the client's clock avoids moving backwards | recorded summary: "Clock: the wall clock, clamped. A reading earlier than the last one the process used is not used, and the last one is used again." | `Writing`, `ClockNeverMovesBackwards` |
| 01-7 | Which clock `oldest_queued_age`, `Run.last_store_at`, and `uuid_v7(now)` read | recorded summary: "Other readings: oldest_queued_age, Run.last_store_at and the run id (uuid_v7(now)) all read the ... negative, while the wall clock is behind." | `Run`, `oldest_queued_age`, `EstablishProductionReporter`, `EstablishFakeReporter`, `StoreBatch` |
| 01-8 | Whether a clamped clock reading is counted or logged | recorded summary: "Clamp reporting: silent, so neither counted nor logged." | `Writing`, `ClockNeverMovesBackwards` |
| 02-1 | What happens to a write naming a tenant for a tenant-free table (OQ 19) | "A2: keep, count, log (Recommended)" | `Table`, `write_drops_tenant`, `FailureKind`, `tenant_dropped`, `TableCounters.tenant_dropped` |
| 02-2 | Whether a named tenant is part of the row or a separate parameter | "Separate parameter (Recommended)" | `fits`, `tenant`, `Table`, `tenant_is_invalid`, `Writing` |
| 11-1 | Declared table lasts as long as its confluence; nothing removes one | "Confirm" | `Confluence`, `Table` |
| 11-2 | Row whose size equals `max_row_size` is accepted; only larger is oversize | "Confirm" | `Confluence`, `max_row_size`, `RefuseOversizeRow`, `DiscardWriteAfterWriterDied`, `RefuseRowWhenQueueFull` |
| 11-3 | Database path is an argument to establish, not `config`, so two establishes can differ | "Confirm" | `EstablishProductionReporter`, `Establishing`, `root`, `location` |
| 11-4 | Leave key-column order interim ("compared as written, order included") to OQ 20 | "Leave to question 20" | Replaced by 26 |
| 11-5 | Leave table identity (`namespace` and `name` together) interim to OQ 10 | "Leave to question 10" | Replaced by 26 |
| 11-6 | Negative values for queue capacity and maximum row size | "Negatives are not allowed." | `CreateConfluence`, `ConfiguredLimitsArePositive`, `Declaring`, `LoudFailure` |
| 11-7 | Record negative limits as settled invalid in OQ 16 while leaving refusal open | "Settled: not valid" | Replaced by 38, "Limits" and 40, "Row size" |
| 11-8 | Establish nested inside an open establish on the same confluence fails loudly | "Confirm" | `EstablishProductionReporter`, `EstablishFakeReporter`, `OneRunInForcePerConfluence`, `Establishing`, `LoudFailure` |
| 11-9 | One establish after another on the same confluence is fine, and each is a new run | "Confirm" | `Confluence.has_run`, `EstablishProductionReporter`, `Run.created`, `EstablishFakeReporter`, `AttachRun` |
| 11-10 | Fake core applies the same declaration, row, and tenant rules as production | "Confirm" | `EstablishFakeReporter`, `DeclareTable`, `RedeclareIdenticalTable`, `RefuseInvalidRow`, `AcceptRowOnFakeReporter` |
| 11-11 | Fake core applies `max_row_size` and refuses larger rows as oversize | "Confirm" | `EstablishFakeReporter`, `RefuseOversizeRow`, `AcceptRowOnFakeReporter`, `FakeReporterRecordsWrite` |
| 11-12 | Conditional confirmation that user-facing fake has no queue bound if caller sees no queue-full refusal | "I just want to confirm that when we say that with the production core it refuses when the queue is ... that behavior. Let me know. Let's confirm." | `EstablishFakeReporter`, `RefuseRowWhenQueueFull`, `Writing`, `NeverFailsNeverBlocks` |
| 11-13 | Fake core has no queue bound, so writes under it are never refused as queue-full | "Confirm" | `EstablishFakeReporter`, `RefuseRowWhenQueueFull`, `AcceptRowByEvicting`, `AcceptRowOnFakeReporter` |
| 11-14 | Fake core has no location, no data writer, and no local databases | "Confirm" | `EstablishFakeReporter`, `CreateRunLocation`, `StartDataWriter`, `FakeRunsHaveNoProductionSettings`, `OnlyProductionRunsHaveLocations` |
| 11-15 | User-facing fake rules vs internal test doubles | "As an aside for the fakes, for some of those questions, I think it is context dependent. For many ... maybe more nuanced and situational." | `EstablishFakeReporter`, `FakeReporterRecords` |
| 11-16 | Confirm that 9a, 9b, 10a, and 10b stand for the user-facing fake core | "Yes, they stand" | `EstablishFakeReporter`, `RefuseOversizeRow`, `RefuseRowWhenQueueFull`, `AcceptRowOnFakeReporter`, `FakeReporterRecords` |
| 11-17 | Definition of `fork_child` and deferring Python `subprocess` worker support | "I'm inclined to confirm, but the "So a worker forked from a parent that had only created a ... want to keep things as simple as possible." | Replaced by 39, "Fork wording" |
| 11-18 | Keep `fork_child` worded as `"made by forking a process in which a confluence existed"` (leaving subprocess workers unsaid) | "Confirm as written" | Replaced by 39, "Fork wording" |
| 11-19 | Whether a process is a `fork_child` is fixed for the life of the process and nothing it does later changes it | "Confirm" | Replaced by 39, "Fork wording" |
| 11-20 | Forked child's inherited copy of a confluence is a confluence of its own, separate from the parent's | "Confirm" | `ForkCopiesConfluence` |
| 11-21 | Forked child's copy of a confluence carries the parent's table declarations at the fork | "Confirm" | `ForkCopiesConfluence`, `InheritedConfluenceCarriesState` |
| 11-22 | Forked child's copy of a confluence has no run, even if the parent had one | "Confirm" | `ForkCopiesConfluence`, `latest_run`, `InheritedConfluencesStayInert` |
| 11-23 | Forked child's copy of a confluence carries the parent's open client handles, still open | "Confirm" | `ForkCopiesConfluence`, `InheritedConfluenceCarriesState` |
| 11-24 | Leave loud refusal of a fake core on an inherited confluence in a forked child to OQ 23 | "Leave to question 23" | `EstablishFakeReporter`, `InheritedConfluencesStayInert`, open question 23 |
| 11-25 | Confluence created by a forked child for itself after the fork may be given a fake core | "Confirm" | `CreateConfluence`, `origin`, `fork_child`, `EstablishFakeReporter` |
| 11-26 | Under a fake core, an accepted row is counted in `accepted` and added to the fake's record | "Confirm" | `AcceptRowOnFakeReporter` |
| 11-27 | Under a fake core, an accepted row is given no position | "Confirm" | `RecordedWrite`, `position`, `AcceptRowOnFakeReporter`, `last_position` |
| 11-28 | Under a fake core, an accepted row is neither queued nor stored | "Confirm" | `AcceptRowOnFakeReporter`, `OnlyProductionRunsHoldRows` |
| 11-29 | Fake core's record includes writes discarded while in force (closed handle, establish ending) with their outcomes | "Confirm" | `DiscardWriteThroughClosedHandleInPython`, `DiscardWriteThroughClosedHandleInRust`, `DiscardWriteWhileClosing`, `FakeReporterRecordsWrite`, `DiscardWriteToForeignTable` |
| 11-30a | Each write in fake core's record carries a flag (`tenant_dropped`) saying whether an accepted write dropped a tenant | "Confirm" | `RecordedWrite`, `tenant_dropped`, `AcceptRowOnFakeReporter`, `FakeReporterRecords` |
| 11-31 | In fake core's record, `tenant_dropped` is false for every write that was not accepted | "Confirm" | `RecordedWrite`, `FakeReporterRecordsWrite`, `tenant_dropped` |
| 11-32 | That a row's write dropped a tenant is not handed over to the collector | "Confirm" | `Row`, `tenant_dropped`, `HandOver`, `exposes` |
| 11-33 | Fixed write-check order: closed handle, no run, closing, misfit, oversize, queue full, else accepted | "Confirm" | `DiscardWriteToForeignTable`, `DiscardWriteAfterWriterDied` |
| 11-34 | Row's position is assigned at acceptance, before storage, so later loss leaves a visible gap | "Confirm" | `AcceptRowByEvicting`, `AcceptRow`, `HandOver`, `PositionsOnlyIncrease` |
| 11-35 | Row's `observed_time` is read from the client's clock at acceptance, not when stored | "Confirm" | `Row`, `observed_time`, `AcceptRowByEvicting`, `AcceptRow` |
| 11-36 | Tenant-scoped keyed state table holds latest value per tenant and key | "Confirm" | `slot`, `Row.shares_slot_with`, `OneStoredValuePerSlot`, `HandOver`, `LatestValuePerKey` |
| 11-37 | In a tenant-scoped keyed state table, unattributed rows form a group of their own | "Confirm" | `slot`, `Row.shares_slot_with`, `HandOver`, `LatestValuePerKey` |
| 11-38 | Whether one client handle may be shared across threads/tasks (made OQ 27 with research directive and shared interim) | "option 3, undecided. In that open question, be sure to provide a directive to search prior art for ... of the rust client versus the Python client." | Replaced by 26 |
| 11-39 | Data writer holds one batch at a time | "Confirm" | `TakeBatch` |
| 11-40 | Data writer takes no new batch once establish has begun to end | "Confirm" | Replaced by 39, "Exit wait" |
| 11-41 | In a keyed state table, latest value is the one with highest position regardless of storage order | "Confirm" | `Row.is_superseded`, `StoreRow`, `StoreSupersededKeyedRow`, `LandStuckRow`, `LandSupersededStuckRow` |
| 11-42 | Batch in hand when data writer dies is lost and counted in `lost_store_failed` | "Confirm" | `LoseRowToStoreFailure`, `DataWriterDiesUnexpectedly` |
| 11-43 | Leave queuing writes after data writer dies undecided (OQ 30) with interim queuing until full | "option 3, undecided. Overall, that sounds fine for now, just as it says this is interim behavior. ... in memory, that's probably unacceptable." | Replaced by 20 and 38, "Dead writer" |
| 11-30 | Purging is the data writer's work, so nothing is purged once the data writer has stopped (at end or death) | "Confirm" | Replaced by 41, "Dead writer" |
| 11-44a | `stored_position` is the highest position at or below which nothing is still waiting (`queued` or `in_hand`) | "Confirm" | `settled_through`, `Run`, `stored_position`, `RunDiagnostics` |
| 11-45a | A hand-over offers no row above `stored_position`, even one already stored | "Confirm" | Replaced by 39, "New files" and 40, "Push format" |
| 11-46a | Confirmation naming a position above `stored_position` is refused and changes nothing | "Confirm" | Replaced by 40, "Confirm" |
| 11-47a | Confirmation naming a position at or below `confirmed_position` changes nothing | "Confirm" | Replaced by 40, "Confirm" |
| 11-48a | Leave interim ("production run ends only once its data writer has stopped") at first place to OQ 26 | "Leave to question 26" | Replaced by 39, "Exit wait" |
| 11-49a | At the end of establish, stopping is the data writer's own act, not stopped from outside | "Confirm" | `DataWriterStopsAtTheEnd`, `Storing`, `DataWriterStops` |
| 11-50a | Leave interim ("run ends after the data writer has stopped") at second place to OQ 26 | "Leave to question 26" | Replaced by 39, "Exit wait" |
| 11-51a | Whether the wait at the end of establish is bounded | "It should be bounded." | `Run.past_shutdown_limit`, `shutdown_timeout`, `ShutdownLimitExpires`, `FinishClosing`, `Establishing` |
| 11-52a | Record bounded wait as settled in OQ 26 while leaving the bound and timeout outcome open | "Settled: bounded" | Replaced by 39, "Exit wait" |
| 11-53a | Whether per-table counters belong to a run and start at zero, or accumulate across runs (OQ 28) | "Undecided" | `TableCounters`, `OpenCountersForLateTable`, `AttachRun`, open question 28 |
| 11-54a | Rows lost at shutdown are logged like any other loss (onset at first loss, total when run ends) | "Confirm" | `DiscardQueuedRow`, `TimeOutInHandRow`, `FailureCounted`, `OpenFailureEpisode`, `LogOnset` |
| 11-55a | Diagnostics snapshot keeps describing the most recent run after it has ended | "Confirm" | `Confluence.latest_run`, `Diagnostics`, `RunDiagnostics` |
| 11-56a | Whether diagnostics snapshot describes the most recent run only, or keeps/sums earlier runs (OQ 29) | "Undecided" | `RunDiagnostics`, open question 29 |
| 11-57a | Whether 9a stands after ticket 16's fake survey, and idea of investigating a second strict fake | "Overal I think option 1, So that it provides users a way to experience a production-like experience ... fake can go ahead and be confirmed." | `EstablishFakeReporter` |
| 11-58a | Whether confirmation of statement 7 (nested establish fails loudly) stands after ticket 16's findings | "It stands" | `EstablishProductionReporter`, `EstablishFakeReporter`, `OneRunInForcePerConfluence`, `Establishing`, `LoudFailure` |
| 11-59a | Whether confirmation of statement 8 (sequential establishes on one confluence) stands after ticket 16's findings | "It stands" | `Confluence.has_run`, `EstablishProductionReporter`, `EstablishFakeReporter`, `AttachRun` |
| 11-44 | Whether a host that creates a confluence and writes without ever establishing has turned the client off or meant writes to be recorded | "Turned off" | `DiscardWriteWithoutRun`, `discarded_not_established` |
| 11-45 | Whether a forked child's inherited confluence has turned the client off or had writes meant to be recorded | "Meant to be recorded" | `ForkCopiesConfluence`, `DiscardWriteWithoutRun` |
| 11-60a | Whether confirmation of statement 40 (shutdown losses logged onset-then-total) stands after ticket 14's research | "It stands" | `DiscardQueuedRow`, `TimeOutInHandRow` |
| 11-61a | Whether the bound or the unfinished batch in hand wins when end-of-establish timeout is reached | "The bound wins" | `Run.ready_to_end`, `past_shutdown_limit`, `ShutdownLimitExpires`, `TimeOutInHandRow`, `FinishClosing` |
| 11-62a | Keep OQ 27 (sharing a handle across threads/tasks) open with shared interim after ticket 16's partial research | "Keep open" | Replaced by 26 |
| 11-63a | Keep OQ 30 (writes after data writer dies) open with queuing interim after ticket 13's research | "Keep open" | Replaced by 20 and 38, "Dead writer" |
| 11-64a | Keep OQ 28 (per-run vs accumulating table counters) open after ticket 14's research | "Keep open" | `TableCounters`, open question 28 |
| 11-65a | Keep OQ 29 (diagnostics snapshot describing most recent run only vs earlier runs) open after ticket 14's research | "Keep open" | `RunDiagnostics`, open question 29 |
| 11-66a | Whether statement 17's single confirmation covers both closed-handle and establish-ending discarded writes in fake's record | "One answer is enough" | `DiscardWriteThroughClosedHandleInPython`, `DiscardWriteThroughClosedHandleInRust`, `DiscardWriteWhileClosing`, `FakeReporterRecordsWrite` |
| 11-52 | Structured concurrency as the general aim, with not joining the data writer at the shutdown bound as the exception | "We do still want to follow, in the general case, the ideals of structured concurrency. But I ... better off doing what the other clients do." | `Run.ready_to_end`, `ShutdownLimitExpires`, `BoundedEndOfEstablish` |
| 11-53 | Reword `LatestValuePerKey` (and purge comment) from `"key"` to `"slot"` while keeping general `"latest value per key"` description | "Say slot" | `TableKind`, `HandOver`, `LatestValuePerKey` |
| 11-54 | Confirm option 1 ("The bound wins": end of establish returns at the bound without waiting further for the data writer) | "Yes, option 1" | `Run.ready_to_end`, `ShutdownLimitExpires`, `TimeOutInHandRow`, `FinishClosing`, `Establishing` |
| 11-55 | Keep sentence in specification stating maintainer wants ideals of structured concurrency followed in the general case | "Keep the paraphrase" | `structured`, `concurrency`, `ideals` |
| 12-1 | Keying/identifying rows across duplicate resends by a UUIDv7 id and a monotonic counter | "You say that a duplicated time series row is not safe to resend. Well, lets assign each timeseries ... MVP worthy option that is still correct." | `position`, `uuid_v7`, `Run`, `EstablishProductionReporter`, `AcceptRowByEvicting` |
| 12-2 | When a stored keyed value may be purged locally | "Locally it can be purged anytime after a push/pull has happened after the last seen (i.e. if the ... data locally and less data to transmit)." | `StoreRow`, `ReplaceKeyedValue`, `ConfirmFile`, `DeleteFinishedFile`, `PurgeFileRow` |
| 14-1 | Structured self-logging to host logs: log immediately at failure onset, then throttle/summarise following standard practice | "Also generally speaking we should log to the hosts logs (structured), but we need to make sure that ... referring to logging to the host logs)." | `OpenFailureEpisode`, `LogOnset`, `CountIntoEpisode`, `ReportEpisodesAtEnd`, `LogTotal` |
| 14-2 | Basis of `OnsetThenTotal` in the specification | "OTel Rust's rule, adopted" | `HostLog`, `OnsetThenTotal` |
| 14-3 | Which Rust logging crate `"the language's standard logging facade"` means (OQ 31) | "Leave it open" | `HostLog`, `StandardFacade`, open question 31 |
| 14-4 | Whether attaching Python's `NullHandler` counts as installing a handler (OQ 32) | "Leave it open" | Replaced by 38, "NullHandler" |
| 14-5 | Log level for a dropped tenant (OQ 33) | "Reconsider the level"; "Leave as an open question.." | `HostLog`, `StandardFacade`, open question 33 |
| 15-1 | What the client enforces when a table definition changes between deployments | "Nothing; each run describes itself"; "I'm leaning towards this for the MVP, ... just Prometheus to see how we would compare." | `Declaring`, `NothingAcrossProcesses`, `HandOver`, `WholeFilePush`, `Confluence` |
| 15-2 | When a table may be declared | "Any time, effective at once"; "Is this common among similar libraries and frameworks?" | `DeclareTable`, `OpenCountersForLateTable` |
| 15-3 | Reconciling `NothingAcrossRuns` with `DeclareTable` refusing a changed redeclaration in a later run on the same `Confluence` | "Decide with open Q6" | `Declaring`, `NothingAcrossProcesses`, `DeclareTable`, `RedeclarationReturnsTheSameTable` |
| 15-4 | Whether the specification's start-up reason for `Declaring` failing loudly covers a table declared during a run | "Hand it to ticket 16" | Replaced by 20 and 26 |
| 16-1 | Global `Confluence`, top-level `establish` configuring production or fake, and scoped `get_client` handle (`with` block in Python) | "A mix of this and option1. Have a "Confluence" object created at the global scope. It is then used ... or does not feel like idiomatic Rust. ..." | `Scope`, `Confluence`, `ClientHandle`, `CreateConfluence`, `EstablishProductionReporter` |
| 16-2 | Which calls may fail loudly and which must be swallowed and counted | "Whatever option is most idiomatic while also within those boundaries, what's considered idiomatic, ... experience and the best operator experience." | `Declaring`, `LoudFailure`, `Establishing`, `Writing`, `NeverFailsNeverBlocks` |
| 16-3 | Behaviour 3 question: whether a host that never establishes or a forked child's copy has turned the client off or meant writes to be recorded | "Add a note to ticket 11 to review this report and its findings. And any other ticket that should take this report into consideration." | Replaced by 11 |
| 17-1 | Forked child calling establish with a different location, and single writer process | "This should fail loudly. There can be only one writer process, Especially if we go with DuckDB." | `EstablishProductionReporter`, `NoProductionRunInAForkedChild`, `Establishing`, `LoudFailure`, `fork_child` |
| 20-1 | OQ 12: bounded retry before dropping a failed batch? | "Drop at once" | `FailBatch`, `FailAnotherBatch`, `LoseRowToStoreFailure` |
| 20-2 | OQ 14: dead data writer stays stopped or restarted? | "Stays stopped"; "For the MVP, let's go with this option ... Later, after the MVP, we should reassess." | `DataWriter`, `terminal`, `DataWriterDiesUnexpectedly` |
| 20-3 | OQ 30: writes after data writer dies—queue or discard at once? | "Discard at once" | `DiscardWriteAfterWriterDied`, `DataWriterDiesUnexpectedly`, `WriteOutcome.discarded_writer_stopped`, `TableCounters.discarded_writer_stopped`, `FailureKind.writer_stopped` |
| 20-4 | Where the note on OQ 14 should go | "Comment, your words" | `DataWriterDiesUnexpectedly` |
| 20-5 | Apply ticket 13's proposed basis wording, adapted? | "Apply, adapted" | `FailBatch`, `DataWriterDiesUnexpectedly`, `Storing` |
| 20-6 | OQ 15: is hand-over a push or a pull? | "Push" | `Scope`, `BeginPushFile`, `HandOver`, `WholeFilePush` |
| 20-7 | OQ 8 part 1: what bounds local databases when uncollected? | "Size" | `run_disk_limit`, `root_disk_limit`, `Claim.is_over_disk_limit`, `DeleteOwnFileAtLimit`, `DeleteSweptFileAtLimit` |
| 20-8 | OQ 8 part 2: what is lost at the disk size bound? | "Oldest first" | `Claim.is_next_at_limit`, `DeleteOwnFileAtLimit`, `DeleteSweptFileAtLimit`, `DiskLimits` |
| 20-9 | OQ 7: which collector confirms when >1 reads an instance? | "One collector" | `Run.endpoint`, `EstablishProductionReporter`, `ProductionRunsHaveValidEndpoint`, `ConfirmFile`, `Collector` |
| 20-10 | OQ 25: should hand-over carry stored position? | "Leave it open" | Replaced by 40, "Confirm" |
| 20-11 | OQ 17: what becomes of pull condition on one-process rule? | "Drop the condition" | Replaced by 39, "Layout" |
| 20-12 | OQ 13 part 1: declared version or definition hash? | "Leave it open" | open question 13, `Declaring` |
| 20-13 | OQ 13 part 2: should columns carry stable ids? | "No ids" | `ColumnDefinition`, `Declaring` |
| 20-14 | OQ 20: what makes a declaration valid? | "Research first" | Replaced by 26 and 40, "Name rules" |
| 20-15 | OQ 18: are confluence, establish and core final names? | "Keep all three"; "Rename only core. You can suggest ... and I like it, but I'm open to alternatives." | `Confluence`, `ReporterKind`, `Establishing`, `core`, `reporter` |
| 20-16 | OQ 27: one client handle from several threads or tasks? | "Research first" | Replaced by 26, Q32 |
| 20-17 | Ticket 15's case: declaring refused during a run | "Follow-up ticket" | Replaced by 26, Q23 |
| 20-18 | What should `core` be renamed to? | "Name it later"; "Do some research to see if there are ... prior art that we could borrow names from." | Replaced by 26, Q49 |
| 20-19 | Keep `confluence` final, keep open, or rename? | "Keep, still open" | Replaced by 26, Q50 |
| 20-20 | Offer a second, strict fake core? | "No strict fake" | `ReporterKind`, `EstablishFakeReporter` |
| 20-21 | OQ 23: fake core on inherited confluence in forked child? | "Leave it open" | `EstablishFakeReporter`, open question 23 |
| 20-22 | OQ 24: write to table declared on another confluence? | "Discard, counted" | `Confluence.discarded_foreign_table`, `WriteOutcome.discarded_foreign_table`, `DiscardWriteToForeignTable`, `Diagnostics`, `EveryWriteIsCountedOnce` |
| 20-23 | Q21 put again: offer a strict fake core? | "No strict fake" | `ReporterKind`, `EstablishFakeReporter` |
| 20-24 | Q10 put again: one collector or several? | "One collector" | `Run.endpoint`, `EstablishProductionReporter`, `ProductionRunsHaveValidEndpoint`, `ConfirmFile`, `Collector` |
| 20-25 | `EveryWriteIsCountedOnce` wording on OQ 24 exception | "State the settled part" | Replaced by 38, "Other table" |
| 20-26 | `DataWriterDiesUnexpectedly` comment naming OQ 30 | "Name the question" | Replaced by 38, "Dead writer" |
| 20-27 | Glossary intro distinguishing `core` vs `confluence` provisional status | "Say which is which" | Replaced by 26, Q51 |
| 25-1 | Initial marking of prototype divergences D1, D2, D4, D5, D6 | "to be carried into the specification, in a change of their own" | Replaced by 25, Q1 and 25, Q3 |
| 25-2 | D2, D5, D6: keep closed set of cores + add OQ on host-supplied cores? | "Closed, plus a question (Recommended)" | open question 34, `core`, `reporter` |
| 25-3 | D1: one `HostEstablishes` event taking core, keeping `Run.location` | "D1 I take as settled in Astra's form ... taking the core, with Run.location kept..."; "The maintainer added nothing about D1." | Replaced by 39, "Location" |
| 25-4 | D3: establish refusal reasons/order and `not confluence.is_inherited` guard? | "Guard only (Recommended)" | `EstablishProductionReporter`, `EstablishFakeReporter` |
| 25-5 | D4: fake core's records across runs (per run vs latest only)? | "Keep the spec (Recommended)" | `Run.recorded_writes`, `RecordedWrite`, `FakeReporterRecords` |
| 25-6 | Fake establish naming a location / production without location (OQ 35) | "Open question 35"; "Fake probably should not receive a ... These should be type or compiler errors.." | Replaced by 39, "Location" |
| 26-1 | OQ 20: one character/case rule for table, namespace and column names? | "One rule for all" | `valid_name`, `TableDefinition.has_valid_names`, `DeclareTable` |
| 26-2 | OQ 20: refuse declaration listing two columns of one name? | "Refused" | `TableDefinition.has_valid_columns`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-3 | OQ 20: character rule (allowed set, refused list, or any)? | "An allowed set" | `valid_name`, `TableDefinition.has_valid_names`, `DeclareTable` |
| 26-4 | OQ 20: is a name's case folded? (1st asking) | "Leave it open"; "If we were to use duckdb or apache ... result in the fewest surprises for the user." | Replaced by 40, "Name rules" |
| 26-5 | OQ 20: is a name's length limited? | "A limit, refused above" | `valid_name`, `TableDefinition.has_valid_names`, `DeclareTable` |
| 26-6 | OQ 20: are some words reserved? | "Some words reserved" | `TableDefinition.has_valid_names`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-7 | OQ 20: which allowed character set? | "ASCII letters, digits, _" | Replaced by 40, "Name rules" |
| 26-8 | OQ 20: case, put again with advice (2nd asking) | "I guesss this, if it is the most well aligned with our goals? Can you help me to better understand through visuals" | Replaced by 26, Q12 and 40, "Name rules" |
| 26-9 | OQ 20: may a float column be in a key? | "May not" | `TableDefinition.has_valid_key`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-10 | OQ 20: may a json column be in a key? | "May not" | `TableDefinition.has_valid_key`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-11 | OQ 20: case, put a third time with visuals | "Leave it open" | Replaced by 40, "Name rules" |
| 26-12 | OQ 20: may boolean, integer, text, bytes, timestamp form a key? | "Integer and text only" | Replaced by 26, Q63 |
| 26-13 | OQ 20: does key column order matter for equality? | "Order does not matter" | `TableDefinition`, `matches`, `RedeclareIdenticalTable` |
| 26-14 | OQ 20: must every key column be declared? | "Must be declared" | `TableDefinition.has_valid_key`, `key.all`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-15 | OQ 20: refuse a declaration naming one key column twice? | "Refused" | `TableDefinition.key`, `has_valid_key`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-16 | OQ 20: may a key column be optional? | "Refused" | `TableDefinition.has_valid_key`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-17 | OQ 20: may a keyed state table's key be empty? | "Refused" | `TableDefinition.has_valid_key`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-18 | OQ 20: column name colliding with client-added fields? | "Refused" | `valid_name`, `TableDefinition.has_valid_names`, `DeclareTable` |
| 26-19 | OQ 20: when do validity checks run (switchable)? | "At declaration" | `DeclareTable`, `RedeclareIdenticalTable`, `DeclaredTablesAreValid` |
| 26-20 | Confirm composed Set a edits and narrowed OQ 20 opening | "Carry, opening narrowed" | Replaced by 26, Q63 and 40, "Name rules" |
| 26-21 | OQ 10: does every table belong to exactly one namespace? | "Exactly one" | `TableDefinition.namespace`, `TableDefinition.has_valid_names`, `valid_name`, `DeclareTable` |
| 26-22 | Set c: `@guidance` sentence and `LoudFailure` for mid-run refusal | "Record an open question" | `Declaring`, open question 36 |
| 26-23 | Set c: will third-party libraries declare tables? | "Libraries will" | `Declaring`, open question 36, `Component`, `TableDefinition.component`, `DeclareTable` |
| 26-24 | OQ 10: is there a default namespace? | "No default" | `TableDefinition.namespace`, `DeclareTable` |
| 26-25 | Where the answer that libraries declare tables is recorded | "Both"; "I'd also like you to create a ticket to ... would look like in practice). /to-tickets" | `Declaring` |
| 26-26 | Note in OQ 36 that third-party libraries will declare tables? | "Add the note" | open question 36 |
| 26-27 | OQ 27: shared handle, one at a time, or split? (1st asking) | "Leave it open"; "i'm leaning this way because of the ... languages may behave differently here." | Replaced by 26, Q32 |
| 26-28 | Record maintainer's leaning in OQ 27? | "In your words" | Replaced by 26, Q39 |
| 26-29 | What becomes of OQ 27's two stale sentences? | "Point to research 22" | open question 27 |
| 26-30 | OQ 27 put again with context (plus closed-handle note) | "One at a time"; "For python, if attempting to write to a closed client handle, it should raise, imo." | open question 27, `DiscardWriteThroughClosedHandleInPython`, open question 37 |
| 26-31 | Is the tenant ambient or explicit on the handle? | "Explicit, as specified" | `ClientHandle.tenant`, `OpenClientHandle`, `AcceptRow` |
| 26-32 | OQ 27: may a handle pass between threads/tasks? | "Stays where opened" | open question 27 |
| 26-33 | OQ 27: how does the Python client hold the rule? (1st asking) | "Documentation only" | open question 27 |
| 26-34 | Python write through closed handle (OQ 37) | "Settle: Python raises" | `DiscardWriteThroughClosedHandleInPython`, `DiscardWriteThroughClosedHandleInRust`, `ClientHandle`, open question 37 |
| 26-35 | OQ 27: does this count as one behaviour for Rust and Python? | "One behaviour" | open question 27, `Scope` |
| 26-36 | Keep or drop earlier leaning in OQ 27? | "Drop it" | open question 27 |
| 26-37 | Replace `SharedHandle` with `OneThreadOrTaskPerHandle`? | "Restate the guarantee" | open question 27 |
| 26-38 | Confirm composed Set d edits before carrying | "Carry as shown" | open question 27, open question 37, `NeverFailsNeverBlocks` |
| 26-39 | Core's last question: rename `core` to `recorder`, `hub`, or `reporter`? | "reporter" | `ReporterKind`, `Run.reporter`, `EstablishProductionReporter`, `EstablishFakeReporter`, `AcceptRowOnFakeReporter` |
| 26-40 | Confluence's last question: keep final, keep open, or `router`? | "Kept and final" | `Confluence` |
| 26-41 | Confirm composed Set e edits (`core -> reporter`, `confluence` final, remove OQ 18, keep `"report"` verbs/statuses) | "Carry as shown" | `ReporterKind`, `Run.reporter`, `EstablishProductionReporter`, `EstablishFakeReporter`, `AcceptRowOnFakeReporter` |
| 26-42 | Confluence's added names (`provider`, `proxy`, or stick with `confluence`)? | "None of these, We are sticking with Confluence." | `Confluence` |
| 26-43 | Core's last question put again (`reporter` vs `processor`)? | "reporter" | `ReporterKind`, `Run.reporter` |
| 26-44 | OQ 20, two columns of one name, put again with corrected evidence | "Refused (as carried)" | `TableDefinition.has_valid_columns`, `DeclareTable`, `DeclaredTablesAreValid` |
| 26-45 | OQ 20, key types put again with corrected evidence | "All five may" | `TableDefinition.has_valid_key`, `ColumnType`, `DeclareTable` |
| 26-46 | OQ 36 wording summarizing research 23: keep or correct? | "Keep as approved" | open question 36 |
| 26-47 | Add pointers to OQ 37 in `ClientHandle`, Writing comment, and `EveryWriteIsCountedOnce`? | "Add the pointers" | `ClientHandle`, `EveryWriteIsCountedOnce` |
| 26-48 | OQ 27, Python check, put again with corrected cost | "Documentation only" | open question 27 |
| 26-49 | Confluence's last question put again with crate/PyPI facts | "Kept and final" | `Confluence` |
| 26-50 | Core's last question put again with `"Leave it open"` and crate/PyPI facts | "Reporter is final. So is confluence.  Stop asking me about them." | `ReporterKind`, `Confluence` |

**Tickets 38, 39, 40, 43 and 45.**

| Ticket, dialog (UTC) | Question: answer | Where the specification holds it, or what replaced it |
| --- | --- | --- |
| 38, 12-08 04:08 | Table kinds: "Time series and keyed state" | `TableKind`, `TableDefinition.is_valid` (refuses `snapshot_state`), `DeclareTable` |
| 38, 12-08 04:08 | Hosts: "Python hosts only (Recommended)" | Open questions 31, 37, 38 and 39 wait for Rust hosts; `HostLanguage` keeps both, since the module covers both clients. MVP scope: ticket 42 |
| 38, 12-08 04:08 | Tenant shape: "Ordered key path" | `TenantLevel`, `SuppliedTenant`, `Row.tenant`, `resolve_tenant` |
| 38, 12-08 04:19 | Path shape: "Named, ordered levels (Recommended)", a dict where the language has one | `SuppliedTenant`, `SuppliedLevel`; `AcceptRow`'s comment |
| 38, 12-08 04:19 | Table levels: "Tables declare levels (Recommended)" | `TableDefinition.tenant_levels`, `has_valid_tenancy`, `matches` |
| 38, 12-08 04:34 | Extra levels: "Use the declared ones (Recommended)" | `Table.write_drops_tenant`, `AcceptRow`, `TableCounters.tenant_dropped` |
| 38, 12-08 04:34 | Missing level: "Keep as unattributed (Recommended)" | `Table.tenant_is_complete`, `Attribution`, `AcceptRow`, `OnlyAttributedRowsCarryATenant` |
| 38, 12-08 04:34 | Override: "Write replaces the path (Recommended)" | `let bound = tenant ?? handle.tenant` in every write rule |
| 38, 12-08 04:34 | Level values: "Any text; empty is missing (Recommended)" | `LevelValueKind`, `Table.tenant_is_invalid`, `RefuseInvalidRow` |
| 38, 12-08 05:07 | Same entry: "Equal path and key (Recommended)" | `Row.shares_slot_with`, narrowed to one file by 39, "New file per publish" |
| 38, 12-08 05:07 | Row size: "Encoded size, later" | Replaced by 40, "Value bytes, 256 KiB" |
| 38, 12-08 05:07 | Other table: "New counter (Recommended)" | `DiscardWriteToForeignTable`, `Confluence.discarded_foreign_table`, `Diagnostics` |
| 38, 12-08 05:07 | Dead writer: "New counter; drop queues (Recommended)" | `DataWriterDiesUnexpectedly`, `LoseRowToStoreFailure`, `DiscardWriteAfterWriterDied` |
| 38, 12-08 05:28 | Limits: "Defaults, config only", with a total for each writer | `config`, `CreateConfluence`, `QueueDepthWithinCapacity`; bytes added by 40 |
| 38, 12-08 05:28 | Keyed queue: "Every write queued (Recommended)" | `AcceptRow`, `RefuseRowWhenQueueFull` |
| 38, 12-08 05:28 | Row shape: "Typed dictionaries (Recommended)" | Python only: ticket 42 (ticket 38, "Python row shape") |
| 38, 12-08 05:28, 05:38 | NullHandler: "Leave it out (Recommended)" | `HostLog.StandardFacade` |
| 38, 12-08 05:38 | Fair sharing: "Drop from the fullest"; in bytes too, by 41, "Queue bytes" | `rows_to_evict`, `AcceptRowByEvicting`, `EvictQueuedRow` |
| 38, 12-08 05:38 | Typed keys: "Both" | Python only: ticket 42 |
| 38, 12-08 05:38 | Python API: "The three calls (Recommended)" | Python only: ticket 42. The events `DeveloperCreatesConfluence`, `HostEstablishes...`, `ApplicationOpensHandle` match it |
| 38, 12-08 05:49 | Own queue: "Refuse the new row (Recommended)" | `TableCounters.refused_when_full`, `RefuseRowWhenQueueFull` |
| 38, 12-08 05:49 | Closed write: "Own error, counted (Recommended)" | `DiscardWriteThroughClosedHandleInPython`, `NeverFailsNeverBlocks` |
| 38, 12-08 05:49 | Values: "Exact types, finite floats (Recommended)" | `fits` |
| 38, 12-08 05:49 | Timestamps: "Any aware datetime (Recommended)" | `fits`, timestamp |
| 38, 12-08 05:54 | JSON: "Python values (Recommended)" | `fits`, json |
| 38, 12-08 05:54 | Accept nine: "Accept all nine (Recommended)" | Open questions 9, 22, 23, 27, 28, 29, 33, 34 and 36, each with its note |
| 38, 12-08 05:54, 06:09 | Defer four; Snapshots: "Defer, refuse for now (Recommended)"; 13 and 31: "Defer both (Recommended)" | Open questions 4, 5, 13 and 31, each with its note |
| 38, 12-08 06:09 | Deletes: "explicit deletes will not be a thing." | `KeyedEntriesAreOnlyReplaced` |
| 38, 12-08 06:52 | None level: "Missing, like \"\" (Recommended)" | `SuppliedLevel`, `empty_text` |
| 38, 12-08 06:52 | Empty path: "It replaces (Recommended)" | `AcceptRow`'s comment; `bound` |
| 38, 12-08 06:52 | T \| None: "Refuse it (Recommended)" | Python only: ticket 42 |
| 39, 12-08 20:30 | Environment: "One container, local disk"; Parent disk: "Wiped with the parent" | Facts about the first application, not rules; `CONTEXT.md` |
| 39, 12-08 20:44 | Exit wait: "Flush, up to 2 seconds (Recommended)" | `BeginClosing`, `ShutdownLimitExpires`, `config.shutdown_timeout`, `BoundedEndOfEstablish` |
| 39, 12-08 20:44 | Layout: "All push, parent sweeps (Recommended)" | `Run`, `Location`, `Claim`, `SweeperClaimsLocation`; the note's later model is out of the MVP |
| 39, 12-08 20:44 | Engine: "DuckDB, bundled" | `DatabaseFile`, `VersionedFileLayout`; linking is ticket 42's |
| 39, 12-08 20:44 | Durability: "A killed process (Recommended)" | `KilledProcessLosesUncounted` |
| 39, 12-08 22:14, 22:36 | Platforms: Apple silicon, and "glibc, x86_64 and ARM (Recommended)" | Not behaviour: ticket 42 |
| 39, 12-08 22:14 | Fork wording: "Copied memory is the test (Recommended)" | `HostProcess.fork_child` |
| 39, 12-08 22:14 | Task folder: "One root, Transect picks (Recommended)" | `Location`, `CreateRunLocation`, `UniqueRunLocationPerRoot` |
| 39, 12-08 22:14 | Location: "Required, and refused (Recommended)" | `EstablishProductionReporter`, `EstablishFakeReporter`, `FakeRunsHaveNoProductionSettings`, `Establishing.LoudFailure` |
| 39, 12-08 22:20 | Stuck write: "Count it lost, keep the lock (Recommended)" | `TimeOutInHandRow`, `StuckBatchLandsLate`, `LandStuckRow`, `ReleaseClaim` |
| 39, 12-08 22:20 | SIGTERM: "No, document it (Recommended)" | Excludes; `Establishing`'s guidance |
| 39, 12-08 22:20 | Leftovers: "At start and while running (Recommended)" | `SweeperClaimsLocation`, `SweepingIsolation`; the interval by 40, "Every 5 seconds" |
| 39, 12-08 22:20 | Damaged file: "Log, count and delete (Recommended)", extended by 41, "Own file" and "Found again" | `MarkUnclosedSweptFileUnreadable`, `MarkFileUnreadable`, `MarkClosedFileUnreadable`, `DeleteFinishedFile` |
| 39, 12-08 22:31 | Disk limit: "100 MiB each, 1,000 total" | `config.run_disk_limit`, `config.root_disk_limit`, `DiskLimits` |
| 39, 12-08 22:31 | Measure: "Space in use, plus the log (Recommended)" | Replaced by 39, "New file per publish" (real bytes on disk) |
| 39, 12-08 22:31 | Failed delete: "option 1, warn and try again later." | `FailDeleteFile`, `FailedDeleteWarning` |
| 39, 12-08 22:31 | Row size: "In ticket 40 (Recommended)" | Replaced by 40, "Value bytes, 256 KiB" |
| 39, 12-08 22:36 | New files: "New file per publish (Recommended)" | `DatabaseFile`, `OpenDatabaseFile`, `CloseOpenFile`, `DeleteFinishedFile`, `size_on_disk` |
| 40, 12-09 00:37 | Collector: "Same cluster or network" | Excludes: no encryption or sign-in in the MVP |
| 40, 12-09 00:37 | Delay: five to ten minutes, configurable, a final push | 40, "5 minutes or 25 MiB" and "Parent yes, tasks optional" |
| 40, 12-09 02:23 | Push format: "Whole DuckDB file (Recommended)" | `HandOver.WholeFilePush`, `VersionedFileLayout` |
| 40, 12-09 02:23 | Receiver: "Required, not contacted (Recommended)", with backoff and jitter | `valid_endpoint`, `EstablishProductionReporter`, `FailPush`, `OnePushAndWaitPerProcess` |
| 40, 12-09 02:23 | Confirm: "Whole file (Recommended)" | `ConfirmFile`, `ThreeOutcomes`; 200 alone became 201 or 200 by 45 |
| 40, 12-09 02:23 | Refused file: "Drop on a clear refusal (Recommended)"; when it is logged and counted, by 41, "Refused file" | `RefuseFile`, `DeleteFinishedFile`, `RefusedFileWarning` |
| 40, 12-09 02:30 | Close file: "5 minutes or 25 MiB (Recommended)" | `CloseOpenFile`, `file_age_reached`, `config` |
| 40, 12-09 02:30 | Sweep pace: "Every 5 seconds (Recommended)", "make it configurable" | `config.sweep_interval`, `SweepingIsolation` |
| 40, 12-09 02:30 | Final push: "Parent yes, tasks optional (Recommended)" | `EstablishProductionReporter` (`does_final_push`), `Run.ready_to_end` |
| 40, 12-09 02:30 | Push limits: "30 s, one, up to 60 s (Recommended)", "make it configurable" | `BeginPushFile`, `FailPush`, `AtMostOnePushPerProcess`, `config` |
| 40, 12-09 02:35 | Push errors: "Snapshot and logs (Recommended)" | `RunDiagnostics`, `FailedPushWarning`, `TwoChannels` |
| 40, 12-09 02:35 | Row size: "Value bytes, 256 KiB" | `size_of`, `config.max_row_size` |
| 40, 12-09 02:35 | Name rules: "Lower case, 63 (Recommended)" | `valid_name`, `has_valid_names` |
| 40, 12-09 02:35 | Field names: "_transect_ prefix, short list (Recommended)" | `has_valid_names`; the tenant field by 45, "Flat level columns" |
| 40, 12-09 02:49 | Test server; Done check: "Small in CI, full at sign-off (Recommended)" | Not in the specification: ticket 40's hand-back |
| 40, 12-09 02:49, 03:02 | Producer id: "Design it now" | Ticket 43 |
| 40, 12-09 03:04 | Queue memory: "Add a 64 MiB limit (Recommended)" | `config.queue_byte_limit`, `Run.passes_byte_limit`, `QueueBytesWithinLimit` |
| 40, 12-09 05:12, 05:13 | Lost rows: "Totals are enough (Recommended)"; Test capture: "Fake reporter is enough" | `EstablishFakeReporter`; no production change |
| 43, 12-09 06:30 | Run parts: "Require service (Recommended)", as a nested object | `ProducerSettings`, `Producer`, `EstablishProductionReporter` |
| 43, 12-09 06:30 | Auto & fake: "Auto with opt-out (Recommended)" | `HostMode`, `include_pid`, `detected_host`, `detected_pid`, `FakeRunsHaveNoProductionSettings` |
| 43, 12-09 06:53, 07:04 | Where kept, Producer id: "The run id (Recommended)" | `HandOver` (`row.run.id`, the producer of each run), `WholeFilePush` |
| 43, 12-09 06:53 | Component: "Declarer on table (Recommended)" | `TableDefinition.component`, `has_valid_component` |
| 43, 12-09 07:04, 07:06 | Comp. place and shape: "In transect.tables JSON", "Name and version (Recommended)" | `Component`; the layout is in the hand-backs |
| 43, 12-09 07:04 | Log run id: "Return from establish only" | `RunIdReturned`, `RunIdReadable` |
| 43, 12-09 07:04 | Task logs: "Optional parent_run_id (Recommended)" | `ProducerSettings.parent_run_id`; `Establishing`'s guidance |
| 43, 12-09 07:36 | Bad optional: "Fail loudly (Recommended)" | `ProducerSettings.is_valid`, `Establishing.LoudFailure` |
| 43, 12-09 07:36, 07:37 | Broken file: "500, keep and retry (Recommended)"; Stuck file: "Disk limits are enough (Recommended)" | `FailPush`, `ThreeOutcomes`, `DeleteOwnFileAtLimit`, `DeleteSweptFileAtLimit` |
| 45, 12-10 07:44 | Run ids "UUID", Attribution "VARCHAR", Integers "Signed, as today" | The layout, in ticket 45's hand-back; Excludes points there |
| 45, 12-11 03:35 | Tenant "Flat level columns", Timestamps "TIMESTAMPTZ for both" | The layout, in ticket 45's hand-back |
| 45, 12-11 04:14 | Constraints: "None (Recommended)" | `VersionedFileLayout`; `ThreeOutcomes` (the 500s) |
| 45, 12-11 04:14 | Request: "PUT, 201 then 200 (Recommended)" | Excludes: the wire is in ticket 45's hand-back; `ConfirmFile` |
| 45, 12-11 07:25 | Declared json: VARCHAR, "sort the keys" | `size_of` (sorted keys), `VersionedFileLayout` |
| 45, 12-11 07:34 | Who compares: "Both; the collector may bound" | `ThreeOutcomes`, `AtLeastOnce` |
| 45, 12-11 07:34 | Definition: "Text, like json (Recommended)"; Provenance: "No; readers add it (Recommended)" | The layout, in ticket 45's hand-back |
| 45, 12-11 07:37 | Mismatch: "Refuse it, 422 (Recommended)" | `ThreeOutcomes`, `RefuseFile` |

**Tickets 31 and 32, `CONTEXT.md`, and answers the first review found missing.**

| Source | Question: answer | Where |
| --- | --- | --- |
| `CONTEXT.md`, 2026-12-07 | "A parent process runs each task in a separate process through subprocess calls"; "The parent and the task processes all write rows through Transect." | Scope, `HostProcess.fork_child`, `OneHolderPerLocation` |
| `CONTEXT.md`, 2026-12-07 | "The MVP is done when rows are stored locally, pushed to a minimal test receiver and confirmed by it." | `ConfirmFile`; the check is in ticket 40's hand-back |
| `CONTEXT.md`, 2026-12-07 | Order across processes: "We are not trying to solve ordering problems across processes ..." | `LatestValuePerKey` |
| `CONTEXT.md`, 2026-12-07 | Up to 8 tasks, "A wide mix", "100,000 or more" rows, uses DuckDB itself | Facts, not rules; ticket 42 |
| 31, line 204 | UUIDv7 "is being requested and is required because it is sortable" | `uuid_v7`, `Run.id` |
| 32 | Four answers, all about process | None |
| 38, "Typed keys", its note | "as long as it doesn't end up being too much of a pain" | Python only: ticket 42 |
| 39, "Exit delay" and "Task kills" | A question back, answered by "Exit wait"; "Rarely stopped early, Platform or memory kills" | `KilledProcessLosesUncounted`; the first replaced by "Exit wait" |
| 40, "Producer" | Four parts, and "the run id should be available to the client" | Ticket 43; `RunIdReturned`; OpenTelemetry in Excludes |
| 43, "Comp. place", its note | "maybe it should be a class so that it is structured" | `Declaring` guidance, `Establishing` guidance |

### The trace of the first application

Rules are named as the specification now has them. P is the parent's run, T a task's. "Moves" names what changes in the snapshot. A row's fate is in bold. The trace written before the first review, and its corrections, are summed up under "Review".

**1. The parent starts, declares its tables and establishes.**

| Event | Rule | State | Moves |
| --- | --- | --- | --- |
| The module is imported | `CreateConfluence` | confluence, no run | four confluence-wide counters at 0 |
| A table is declared | `DeclareTable`. An identical one again: `RedeclareIdenticalTable`. Anything else is refused loudly | table | `OpenCountersForLateTable`, if a run is in force |
| `with confluence.establish(Production(..., sweep=True))` | `EstablishProductionReporter`, then `CreateRunLocation`, `ClaimOwnLocation`, `AttachRun`, `StartDataWriter` | run `established`, its own location claimed, writer `running` | every table counter at 0 |
| At start, then every 5 s | `SweeperClaimsLocation` for each unclaimed location under the root | swept claims, each with a place in the push line | none |

An unusable root, a bad endpoint, missing or malformed producer settings, a nested establish and a forked child are each refused and leave no run.

**2. The parent writes rows and starts tasks as subprocesses.**

| Event | Rule | State | Moves |
| --- | --- | --- | --- |
| `get_client(tenant=...)` | `OpenClientHandle` | handle `open` | none |
| A write that fits | `AcceptRow` | row `queued` | `accepted`; `unattributed` or `tenant_dropped` where they apply |
| A write that does not | `RefuseInvalidRow`, `RefuseOversizeRow`, `RefuseRowWhenQueueFull`, or `AcceptRowByEvicting` with `EvictQueuedRow` | **no row; an evicted row is `lost_evicted`** | `rejected_*`, or `accepted` and another table's `lost_evicted` |
| The writer opens a file | `OpenDatabaseFile`, `AttachOpenFile` | file `writing` | none |
| It cannot open one | `DropBatchWithoutFile`, `LoseRowToStoreFailure` | writer `failing`; **`lost_store_failed`** | `lost_store_failed` |
| It stores a batch | `TakeBatch`, `TakeRow`, `StoreBatch`, `StoreRow`; for a keyed table also `ReplaceKeyedValue` or `StoreSupersededKeyedRow` | row `in_hand`, then **`stored`** or **`replaced`** | `stored` |
| A store fails | `FailBatch` or `FailAnotherBatch`, `LoseRowToStoreFailure`, which notes a batch that is on disk all the same | writer `failing`, file in doubt; **`lost_store_failed`, and perhaps delivered** | `lost_store_failed` |
| It tests the file | `KeepWorkingFile`, or `CloseUnusableFile`, after which `BeginOpenFile` and `FinishOpeningSealedFile` recover it | the file stays open, or is `sealed` and a new one follows | none |
| 5 minutes (±20%) or 25 MiB | `CloseOpenFile` | file `sealed` | none |
| A push | `BeginPushFile`, `ConfirmFile` | file confirmed | `confirmed_position`, `last_push_at` |
| The delete | `BeginDeletingFile`, `DeleteFinishedFile`, `PurgeFileRow` | file `removed`; **row `purged`** | `purged` |
| `subprocess` starts a task | none: a process that started a new program is not a forked child | the task has its own confluence | none |

**3. The tasks establish, write and exit normally.** Establish and writes go as in 1 and 2, with `sweeps` and so `final_push` false. When the block ends:

| Event | Rule | State | Moves |
| --- | --- | --- | --- |
| The block ends | `BeginClosing`; a later write: `DiscardWriteWhileClosing` | T `closing` | `discarded_closing` |
| The queue drains, the file closes, the run ends | `TakeBatch`, `StoreBatch`, `CloseOpenFile`, `DataWriterStopsAtTheEnd`, `FinishClosing` | rows `stored`, file `sealed`, T `ended` | `stored`; totals by `ReportEpisodesAtEnd`, `LogTotal`, `ReportFailedPushesAtEnd`, `ReportFailedDeletesAtEnd` |
| A push T had begun | none waits for it; it ends in `IgnoreLateConfirmation`, `IgnoreLateRefusal` or `IgnoreLatePushFailure`, or with the process | file kept | none |
| The claim goes | `ReleaseClaim`, or the process ends | location unclaimed | none |
| Within 5 s the parent finds it | `SweeperClaimsLocation` | P's claim, at the back of the line | none |
| Its turn comes | `BeginPushFile` (the file is not opened first), `ConfirmFile`, `BeginDeletingFile`, `DeleteFinishedFile` | file `removed` | P's `last_push_at` |
| The folder goes | `RemoveEmptyLocation`, `ReleaseClaim` | location `gone` | none |

**A task's rows are `stored` in the task's own record, and delivered in a file P confirmed.** If T's own push had reached the receiver, P's is a repeat, confirmed again.

**4. One task is killed with rows queued, in hand and stored.** No rule ends a process. Its claim stops being active.

| Rows | Fate | Where it is said |
| --- | --- | --- |
| queued | **lost, uncounted** | `KilledProcessLosesUncounted` |
| in hand | **lost, uncounted**, unless DuckDB had made the batch durable, even if `COMMIT` had not returned: then they are on disk and are **delivered** | `KilledProcessLosesUncounted`; `SweeperRecoversOpenFile` (or `FinishOpeningSealedFile`, if an earlier run could not open the file), `LandUnfinishedRow` |
| stored, in a closed file | **delivered**, as in 3 | `SweeperClaimsLocation`, `BeginPushFile`, `ConfirmFile` |
| stored, in the open file | **delivered**, once recovered | `BeginOpenFile`, `SweeperRecoversOpenFile`, then as in 3 |
| in a file that cannot be opened | **lost; P counts the file in `unreadable_databases`, not its rows** | `MarkUnclosedSweptFileUnreadable` or `MarkFileUnreadable`, then `BeginDeletingFile`, `DeleteFinishedFile`. If the delete fails, a later run judges the file afresh |
| in a closed file damaged since | pushed as it is. The receiver answers 500, so it is retried and that run's later files wait, **until a disk limit removes it: lost** | `FailPush`, then as in 5. If P cannot open it to count its rows, `MarkClosedFileUnreadable` |

**5. The receiver goes down while rows keep arriving, until the limits are reached.**

| Event | Rule | State | Moves |
| --- | --- | --- | --- |
| A push fails | `FailPush` | file kept, its run to the back of the line; the process waits a random time up to 1 s, doubling to 60 s | `push_failures`, `push_status` failing; one WARNING |
| The wait ends | `EndPushWait`, then `BeginPushFile` for the run whose turn it is | | |
| Files close and pile up | `CloseOpenFile`, `OpenDatabaseFile` | more `sealed` files | none |
| A run passes 100 MiB | finished files first, then the oldest: `BeginDeletingFile`, `DeleteOwnFileAtLimit`, `LoseStoredRow` | file `removed`; **`lost_after_store`** | `lost_after_store`; WARNING at the first, then the total |
| It has no closed file it can delete | `CloseOpenFile` for the limit; the file waits for one push attempt (`BeginPushFile`, `FailPush`) in its ordinary turn, then goes as above | disk may stay over the limit meanwhile | as above |
| The root passes 1,000 MiB | finished files first, then in push order: `BeginDeletingFile` opens the file to count its rows, `DeleteSweptFileAtLimit`, `CountSweptRowsLost` | file `removed`, its run to the back of the line; **rows lost** | P's `swept_rows_lost`; one `SweptFileWarning` for each file |
| A delete fails | `FailDeleteFile` | file kept and passed over | WARNING at the first, then the total |
| Writes outrun storing | as in 2 | as in 2 | as in 2; the snapshot shows queued rows and bytes with both limits |

**6. The receiver returns and one confirmation is lost.** `EndPushWait`, then `BeginPushFile`. The receiver stores the file and answers 201, and the answer is lost: `FailPush`, since the client cannot tell. Later `BeginPushFile` sends the same file again. The receiver knows the format, then finds that it has this run id and file number with the same bytes, and answers 200 without checking the contents again: `ConfirmFile`, `BeginDeletingFile`, `DeleteFinishedFile`. **P's own rows become `purged`, once. A swept task's rows are delivered, and no row counter moves. `push_failures` is 1 higher.** If a disk limit had removed the file before the second push, its rows would count as lost although the receiver has them: too high, never too low.

**7. The parent stops, then starts again and finds what was left.**

- **It stops normally.** `BeginClosing`; later writes are discarded. The queue drains and `CloseOpenFile` and `DataWriterStopsAtTheEnd` follow. `EndPushWaitForFinalPush` ends a wait. There is one last `SweeperClaimsLocation`, then `FinishFinalSweep`. Each file, own or swept, is pushed and deleted in turn as above, then `FinishClosing`, `RemoveEmptyLocation` and `ReleaseClaim`. A swept folder emptied by the very last delete stays for a later sweeping run.
- **At 2 s** `ShutdownLimitExpires`. **Queued and in-hand rows become `lost_shutdown`** (`DiscardQueuedRow`, `TimeOutInHandRow`). **The rows of an undelivered file whose delete is still running are counted as lost** (`CountStuckDelete`). The run ends only after all of these are counted (`Run.shutdown_limit_counted`, `FinishClosing`). A stuck batch may still land and be delivered (`StuckBatchLandsLate`, or `DataWriterDiesUnexpectedly` if the writer dies with it on disk) or fail (`StuckBatchFailsLate`), and a stuck delete may still go through (`IgnoreLateDelete`) or fail (`IgnoreLateDeleteFailure`), after which its rows may be delivered although counted. Files not yet pushed stay on disk, their rows `stored`.
- **It starts again**, with a new run id. `SweeperClaimsLocation` takes every unclaimed location, the old parent's included, and its files go as in 3 and 4. A file whose confirmation was lost is a repeat. In the first application the disk goes with the container, so nothing is left to find (ticket 39, "Wiped with the parent").
- **It is killed while tasks run, in the first application.** The parent and its tasks share one container, so the disk goes too. **Every row not yet pushed, the tasks' included, is lost, uncounted.** The new parent finds an empty root.
- **The same where the disk and the tasks survive.** The old parent's queued and in-hand rows are **lost, uncounted**, and its claims stop being active, the swept ones too. The tasks go on storing and pushing. The new parent passes over their locations until each ends, then sweeps them and the old parent's own.

Every step has a rule, and every row a fate. Two fates are uncounted by design: a killed process's rows in memory, and the rows of a file nobody can open, which count as one file.

### The gaps, and how each was closed

"Asked" means a dialog above settled it. Line numbers in the working list are of the specification at `0902c4d`; they are left out here.

| Gap | What was wrong | How it was closed |
| --- | --- | --- |
| G1 | A store can fail so that DuckDB refuses the open file until it is reopened, and no rule closed it | Asked: "Failed store" |
| G2 | A batch can be on disk although its store reported an error, and no rule covered it | Asked: "Unsure batch" |
| G3 | The data writer may be unable to open a new file, and no rule said what follows | Asked: "New file" |
| G4 | The order of a receiver's checks was a proposal of ticket 45 | Asked: "Repeat check" |
| G5 | Nothing said which receiver a swept file goes to | Asked: "Swept files" |
| G6 | A file found unreadable stayed so for every later run, with nothing on disk to say it, and a later run that opened it had no rule | Asked: "Found again" |
| G7 | The snapshot hid the queue's bytes and its byte limit | Asked: "Snapshot" |
| G8 | A run keeps its place in the push line while idle, which ticket 40 left for this ticket to put | Asked: "Push line" |
| G9 | What a Python write does with the wrong number of dicts | Asked: "Wrong call" |
| G10 | Two sentences contradicted each other on a definition that changes between runs | Asked: "Changed table" |
| G11 | Work after the data writer's death replaced a statement ticket 11 had confirmed, and nobody had asked | Asked: "Dead writer" |
| G12 | A run without a final push leaves a running push or opening behind, against the ideal ticket 11 recorded | Asked: "Task's end" |
| G13 | A delete that a stuck disk finishes after the shutdown limit lost rows uncounted | Asked: "Stuck delete" |
| G14 | A `pandas.Timestamp` is a `datetime` with nanoseconds, so the MVP meets open question 39 | Asked: "Finer times" |
| U1 | Open question 37's Rust half carried no note | Its note now says that ticket 38 deferred it ("the Rust rules for handles wait until after the MVP") |
| U2 | Open question 38 carries no note | Carried. It cannot arise in the MVP, since a Python dict repeats no name |
| U3 | Open question 39 | As G14; removed |
| S1 | Scope, Vocabulary and the glossary left out that an empty file is deleted | Corrected. The specification keeps the marker, since the statement is Derived |
| S2, S3 | Status and the handbook said nothing of answers and markers since November | Corrected from this ticket's "Derived" answer |
| S4 | The glossary had no "slot" | Added |
| S5 | `EstablishFakeReporter` said that no fake write fails | It names the closed handle, which ticket 38 settled |
| S6 | `ConfirmFile` no longer said that one collector alone confirms | Restored from ticket 20, "One collector" |
| S7 | Scope said "One behaviour" for Rust and Python | It names the closed handle (ticket 38, open question 37) |
| S8 | Two comments said "location" for the root folder | Corrected (ticket 39, "Task folder") |
| S9 | The sentence on structured concurrency went when open question 26 did | Restored beside `BoundedEndOfEstablish`, with both exceptions |
| S10 | Two answers of ticket 11 on writes with no run were nowhere in the specification | Added to `DiscardWriteWithoutRun`'s comment |
| S11 | A comment promised that a final push goes before every other | It now says what `BeginPushFile` does. Still Derived |
| S12 | A comment promised that an emptied swept folder always goes | It now says what `RemoveEmptyLocation` does. Still Derived |

Looked for and not found in the specification as ticket 45 left it: two rules for one event that can both fire, and an answer marked "Settled" that the rules do not model. Two guards could not hold in a state that needed them: `FinishOpeningSealedFile` (G6) and `RemoveEmptyLocation` (S12). The second review found defects in this ticket's own first version of the rules, such as a run that could end before it had counted a stuck delete. They are in the table under "Review", with their fixes.

### How it ran

- **Agent and capacity.** The ticket recommends Fable 5.2 (`claude-fable-5-2`). Its usage limit was reached, and the maintainer chose Claude Code with Opus 5.5 (`claude-opus-5-5`) at xhigh effort, in one fresh session that had worked none of tickets 38 to 40, 43 or 45, watched by an orchestrating session. They also asked for good use of Antigravity's Neon and Carbon and of Codex's Astra, to save Claude capacity. So Carbon extracted the answers of tickets 01, 02 and 11 to 19 and Neon those of 20, 25 and 26, both read-only and fenced. A script then checked all 200 of their quotations against the tickets, and found each one word for word. The specification, tickets 38 to 45 and the context file were read here. Claude subagents did only the triage.
- **Dialogs.** Twelve dialogs put 36 questions, on 2026-12-12 and 2026-12-13 UTC. Each option's description opens with the text it leaves. The first hand-back said here that the dialog tool has no preview field. That was wrong as written (corrected 2026-12-14): the tool knows previews, since an answer can carry the preview of the option chosen, and the orchestrating session reports that an option takes a `preview` field. The option schema this session was given lists only a label and a description, and no call here tried a preview. Some answers were questions back or new instructions, and each was answered, put again or carried: "Failed store", "Stuck delete", "Open file", "Finer times", both "Small ones" and "File's age". "Three small" came after the second review, which objected that three statements had been taken as confirmed by silence. The last, "Empty file", came after the extra review round, which objected that a cost was called accepted though no answer accepts it.
- **Measured for the dialogs.** Small throwaway scripts, not committed, with the DuckDB 2.0.1 Python package and no network, on Apple silicon macOS. The brief does not mention running code. The standing note on measured claims asks for it, and `AGENTS.md` keeps it out of commits.
  - An automatic checkpoint was made to fail with DuckDB's own debug setting. Every later statement then failed, `select 1` too, until the file was reopened. An 8 KB batch was in the file afterwards; batches of 160 KB and 800 KB were not.
  - The system was made to refuse writes past a size, standing in for a full disk. Batches failed, `select 1` still worked, the same file took batches once the limit was lifted, and it held exactly the batches reported as stored.
  - A file for one batch of 100 rows took about 10 ms and 0.5 MiB. Opening a file, counting its rows and closing it took about 7 ms, at 0.5 and at 23.5 MiB.
  - One push after another to a small local receiver that hashes, syncs and opens each file took 8 ms at 0.5 MiB and 25 ms at 23.5 MiB. That is loopback, with ordinary syncs, so a real collector will be slower.
  - For "Empty file", with small stand-in tables. With a checkpoint forced to fail on a file's first batch, and the tables made in the same transaction, batches of 20,000 and 110,000 rows left no tables and no rows; a batch of 100 rows was there whole. With the tables committed first, they were there each time. At DuckDB's default checkpoint size, no first batch tried (up to 7.9 MB of values) started a checkpoint. Opening a file and storing 1,000 rows took 9.6 ms with one commit and with two. A process killed before its first commit left a file with no log and no tables. The triager of the last review round measured those last two and ran the rest again, with the same results.
  - `pandas.Timestamp` 2.2.3 is a `datetime` and holds nanoseconds, and reading its fields gives the time cut to the microsecond.
- **Advice before the first dialog.** On the three storing questions and the stuck delete, Astra and Neon each gave neutral advice, as a standing note asks for unclear decisions. They agreed on the first two and differed on the other two, and the dialogs said so.
- **The network.** `just initialize` and `just install-allium` ran as authorised. This session read no web page. The reviewers could read it, read-only. Nothing was pushed, posted or filed.
- **A slip outside the repository.** A cleanup command of a triage subagent deleted `/tmp/null` on the maintainer's Mac, a file that was there before and that nobody here had made or read. The maintainer was told in the session.

### Points to know

**For ticket 42, the decision record**

- What the build decides, within what the rules state: the kind of lock on a location, and that a subprocess does not keep its parent's lock, that a second run in one process respects it, and that no claim is taken on a folder being removed; file names on disk; that a database file and its DuckDB log are deleted together; what a failed opening leaves on disk, if the next file does not use it again; in which order a file and its log are deleted, since a file left without its log may lack its tables; and how a file killed before its tables were committed, which has no log yet (measured with DuckDB 2.0.1), is told from one closed cleanly.
- Also for the build: which thread recovers a run's own file that still has a log, when the run does not sweep or its data writer has died; whether a file is opened at the start or when a batch first needs it, and what a failed early opening does; whether "real bytes on disk" means a file's length or its allocated blocks; and what a Python `write()` with no argument at all does.
- DuckDB's threads, memory and checkpoint size. The checkpoint size decides how often the failure behind "Failed store" can happen: read in DuckDB's source, not run, it is when a file's log passes 16 MiB.
- What the Python documentation must say: a swept file goes to the sweeper's endpoint; times are cut to the microsecond; a write called wrongly shows only in a counter; a closed handle raises even with no run.
- Names of the Python API, the logger and the log fields; how a host says "not given" apart from `None` for `host`; the host name in Rust; and decision 0007's platforms.
- Python-only rules that stay Derived in ticket 38's hand-back (items 14 to 21), less what this ticket settled.
- **Deferred, each still marked Derived** (the choice relayed on 2026-12-14): the 19 statements this ticket added to fill in what the answers leave open. Each was sorted on 2026-12-14 for whether it must be settled before ticket 42. None must. Each is written in the specification, so a developer follows it and does not guess. None adds a loss of rows beyond what a settled answer already costs. None fixes the layout or the wire, and what a counter means can still change in ticket 42, before any release.
  - Seven can lose, refuse or misplace rows, or their count. Three choose only which row or file goes when one must, two decide how a loss is counted, and two concern a file whose rows are already counted or that holds none:
    - a tie in bytes refuses the new row, as a tie in rows does. It refuses one row. Ticket 38's "Own queue" ("the fullest, or tied for fullest": "Refuse the new row") and "Queue bytes" ("Same rule, in bytes") cover it in substance, and the other reading evicts more;
    - a leftover whose next file must be recovered first holds up no other run's at the root's limit. It chooses whose rows go while a recovery is pending. The run passed over keeps its place, as "Oldest busy" and "Queue order" have it;
    - a failed delete is tried again at a later check, so one check never tries a file twice. It chooses which file goes, not how many, as "Oldest busy" has it ("tried again later");
    - a stuck delete's rows go where a finished delete would have counted them. It places the count "Stuck delete" asked for;
    - a keyed value that a landed batch displaced keeps its status, so it is later counted as purged or lost like any stored row. A count can be wrong; no row is lost;
    - a leftover closed cleanly with no data rows is pushed, since nobody opened it, and a receiver stores and confirms it. It could hold up later files only if a receiver answered 500, and the layout of tickets 43 and 45 gives no reason to. This binds the test receiver and the real collector;
    - an open file that holds only rows of a failed store has no age, and the size on disk is checked after each batch, stored or failed. Tickets 39 and 40 said after each stored batch, but as Derived text, not an answer. Rows already counted as lost may be delivered late.
  - Twelve lose nothing. They keep rows, deliver them, or touch only a log or a counter:
    - a run makes one delete at a time;
    - a late delete of a confirmed file purges nothing, and its run's counters do not move;
    - while a file closed for the disk limit waits for its push attempt, or one of the run's own files is being deleted, no further file is closed for the limit;
    - a file is empty when nothing is on disk, while a run's counters and `confirmed_position` follow the run's own record;
    - a tenant key that is not text, with a value of "" or None, is not counted as dropped;
    - the loss of a refused swept file is logged with a `SweptFileWarning`, since the refusal's own record no longer gives a number of rows;
    - a working file could still hold a failed batch, since only two kinds of failure were tried, so the client looks before it deletes a file as empty;
    - the durable batch of a killed process is delivered with its file, and changes no status or counter;
    - an open file with no rows stays open even above a limit;
    - if opening a swept file to count its rows is still running at the shutdown limit, no delete follows it;
    - a file that can no longer be read while it is being pushed ends that attempt as an ordinary failure, and is then found unreadable. "Own file" decides its loss;
    - a leftover whose log a late opening removed may be pushed as it is, without being opened again.

**Open points**

- **Derived statements the MVP depends on stay unconfirmed.** The maintainer chose to see "Only the risky ones", so the acceptance line on them is met for those and not for the rest. 215 lines of the specification still carry the marker.
- **New Derived statements** are deferred to ticket 42, above.
- **Accepted costs**, so that nobody reports them as defects:
  - a file damaged after it was closed cleanly is retried until a disk limit removes it, and its run's later files wait;
  - while the receiver is down, a file closed for the disk limit can hold the disk above it without bound;
  - while its process lives, a count of lost rows can be too high, never too low.
- **Not run:** DuckDB on a disk that is really full, and a delete that hangs. The first was stood in for, as "How it ran" says.

### Review

Two key moments, as the ticket asks: the gap list and the trace before anything was fixed, and the whole change before hand-back.

- **Reviewers.** Conformance: Codex with Astra (`gpt-6-astra`, high effort, read-only, web search). Breakage: Antigravity with Neon (`gemini-4-neon-high`, default mode, fenced). Each worked on its own copy, whose hashes were the same before and after. At the first key moment each wrote its own trace before it opened the author's.
- **Triage.** Claude Code subagents on Opus 5.5 (`claude-opus-5-5`), which had neither written nor reviewed the work: one for the first key moment, another for the first two rounds of the second, and a third for its last round. The one that judged the first also proposed wordings and questions, and Neon reviewed those in round 2.
- **Rounds.** Round 2 of the first key moment went to Neon alone, to keep what was left of Codex's weekly allowance for the second. The author's answer table for tickets 01, 02 and 11 to 19 was finished after the first round had started, so the gaps it added (G11, G12, S9 to S11) were seen first in round 2. The second key moment had a third round, which the maintainer asked for after the first hand-back: Neon alone, on only what had changed since round 2's reviewers read the work.
- **What no reviewer has seen.** The fixes for the rows "Hand-back, 3" below, and the text of the answer "Empty file". The triager proposed or checked each, they were read here, and they passed both checkers. They change one line in the rules, the last check in `FinishOpeningSealedFile`. The rest is comments and guarantees: `file_age_reached`, `OpenDatabaseFile`, `StoreBatch`, `FailBatch`, `CloseOpenFile`, `FinishOpeningSealedFile`, `FileClosing`, `VersionedFileLayout`, `DiskLimits`, `SweepingIsolation` and the guidance of `FileMaintenance`. No reviewer has seen the sorting of 2026-12-14 either, which changed only this hand-back.
- **Ids.** A is Astra and N is Neon. In the first key moment's rows, "Stays Derived" means that the maintainer chose not to be asked about it.
- **Records.** Codex sessions: `01a26784` (gaps), `01a26793` (advice), `01a26c23` and `01a26d63` (hand-back). Antigravity conversations: `9412dafa` and `f3be344e` (gaps), `d65b4544` (advice), `36494060`, `f6b42d73` and `39c8f9cd` (hand-back), and `f1adf9d5` and `d9be1efd` for the extractions.

| Key moment | Round | Id | Reviewer | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- | --- | --- |
| Gaps | 1 | A1a | Astra | "They are pushed" (G2) does not follow from the rules | Valid in part | Gap G2 corrected |
| Gaps | 1 | A1b | Astra | Trace 55 takes the return of `COMMIT` as the moment a batch is durable | Valid | The trace corrected |
| Gaps | 1 | A1c | Astra | G1's 16 MiB trigger is too simple | Valid | Gap G1 corrected |
| Gaps | 1 | A2 | Astra | A delete that finishes after the shutdown limit loses rows that nobody counts | Valid | New gap G13; asked in "Stuck delete"; the specification text corrected |
| Gaps | 1 | A3 | Astra | Final-push priority is promised and not implemented | Valid | The specification text corrected; the statement stays Derived |
| Gaps | 1 | A4 | Astra | A file marked unreadable that a later run can open: no rule completes the opening | Valid | The gap list corrected; gap G6 widened; asked in "Found again" |
| Gaps | 1 | A5 | Astra | The killed-parent trace is not the first application's | Valid in part | The trace corrected |
| Gaps | 1 | A6 | Astra | Trace 78 releases the claim before removing the folder | Valid | The trace corrected |
| Gaps | 1 | A7a | Astra | The answer tables leave out many tickets | Valid | The answers table completed |
| Gaps | 1 | A7b | Astra | "No settled answer is unmodelled" is not supported | Valid | The gap list corrected |
| Gaps | 1 | A8a | Astra | U1 was already deferred | Valid | U1 to U3 reclassified; the specification text corrected |
| Gaps | 1 | A8b | Astra | U2 is outside the MVP | Valid | U1 to U3 reclassified |
| Gaps | 1 | A8c | Astra | U3 is outside the Python timestamp interface | Invalid | No change |
| Gaps | 1 | A9a | Astra | D2 states the UTF-8 rule without its condition | Valid | The statement restated |
| Gaps | 1 | A9b | Astra | D6 leaves out the exceptions to 8 MiB | Valid | The statement restated |
| Gaps | 1 | A9c | Astra | D10 says any broken layout gets 500 | Valid | The statement restated |
| Gaps | 1 | A10.1 | Astra | No group: the closed-handle error with no run in force | Valid | Asked in "Closed handle" |
| Gaps | 1 | A10.2 | Astra | No group: the fake records a write to something that is not a table | Valid | Asked in "Wrong call" |
| Gaps | 1 | A10.3 | Astra | No group: `NotRequired[T \| None]`, the error's name, `Scope`, `tenant=None` | Valid in part | Stays Derived |
| Gaps | 1 | A10.4 | Astra | No group: keys that are not text; `utcoffset()` that raises | Valid | Keys: as "Row shape" in ticket 38 chose. The time: confirmed with the small ones |
| Gaps | 1 | A10.5 | Astra | No group: at most 64 KiB of answer read; content type and other keys ignored | Valid | Stays Derived |
| Gaps | 1 | A10.6 | Astra | No group: what `confirmed_position` means | Valid | Stays Derived |
| Gaps | 1 | A10.7 | Astra | No group: several producers in a file, unknown fields, no value checks | Valid in part | Stays Derived |
| Gaps | 1 | A10.8 | Astra | No group: extension loading, and the empty folder | Valid | Stays Derived |
| Gaps | 1 | A10.9 | Astra | No group: the receiver never hashes its stored copy | Valid | Stays Derived |
| Gaps | 1 | A11-D1 | Astra | Show apart: tables with no columns; skipped and repeated times | Valid in part | Stays Derived |
| Gaps | 1 | A11-D2 | Astra | Show apart: an invalid path; empty extra levels | Valid | Asked in "Tenant shape" |
| Gaps | 1 | A11-D3 | Astra | Show apart: spaces, dropped detected values, component | Valid in part | Stays Derived |
| Gaps | 1 | A11-D4 | Astra | Show apart: the byte-limit rule; a run that does not sweep ignores the root's limit | Valid | Asked in "Refusals" |
| Gaps | 1 | A11-D5 | Astra | Show apart: eviction by bytes; ties | Valid | Asked in "Queue bytes" |
| Gaps | 1 | A11-D6 | Astra | Show apart: file age; sizes are not strict | Valid in part | Stays Derived |
| Gaps | 1 | A11-D7 | Astra | Show apart: one confluence's failure delays another | Valid in part | Stays Derived |
| Gaps | 1 | A11-D8 | Astra | Show apart: no wait for work in progress; the late delete | Valid | Asked in "Task's end"; asked in "Stuck delete" |
| Gaps | 1 | A11-D9 | Astra | Show apart: live files can fill the root's limit; `swept_rows_lost` is not unique rows | Valid | Asked in "Root limit" |
| Gaps | 1 | A11-D10 | Astra | Show apart: every older layout is read for good | Valid in part | Stays Derived |
| Gaps | 1 | A11-D11 | Astra | Show apart: subclasses; swallowed errors; the closed handle | Valid | Asked in "Finer times" |
| Gaps | 1 | A12 | Astra | S1 rests on a Derived premise | Valid | Gap S1 corrected; the specification text corrected |
| Gaps | 1 | N1 | Neon | The answer tables omit 14 tickets and `CONTEXT.md` | Valid | The answers table completed |
| Gaps | 1 | N2.1 | Neon | A commit of 100,000 bytes or more skips the log, so a failed checkpoint loses it | Valid | Gap G1 corrected; gap G2 corrected |
| Gaps | 1 | N2.2 | Neon | Two other paths leave the database unusable | Valid | Gap G1 corrected |
| Gaps | 1 | N2.3 | Neon | A failed sync can leave a durable commit; G2 cites the wrong place | Valid in part | Gap G2 corrected |
| Gaps | 1 | N3.1 | Neon | `RemoveEmptyLocation` cannot fire for the last swept folder at a clean end | Valid | The gap list corrected; new gap S12; the specification text corrected |
| Gaps | 1 | N3.2 | Neon | Trace 78's order is impossible | Valid | The trace corrected |
| Gaps | 1 | N4.1 | Neon | Trace step 5 skips the claim and opening before `DeleteSweptFileAtLimit` | Valid | The trace corrected |
| Gaps | 1 | N4.2 | Neon | Trace step 6: `purged` holds only for own files | Valid | The trace corrected |
| Gaps | 1 | N4.3 | Neon | Trace step 7 skips opening, confirming and some fates | Valid | The trace corrected |
| Gaps | 1 | N5.1 | Neon | S1 is not settled, and its line numbers are wrong | Valid | Gap S1 corrected; the specification text corrected |
| Gaps | 1 | N5.2 | Neon | U1 was already deferred | Valid | U1 to U3 reclassified; the specification text corrected |
| Gaps | 1 | N5.3 | Neon | S8 misses a second stale "location" at 1439 | Valid in part | Gap S8 widened; the specification text corrected |
| Gaps | 1 | N6 | Neon | The final push's priority is promised and not kept | Valid | The specification text corrected |
| Gaps | 1 | N7.1 | Neon | A file that becomes unreadable while it is pushed cannot be marked | Valid in part | Stated in the specification, as Derived |
| Gaps | 1 | N7.2 | Neon | The disk holds no `readable` flag, so a real later run can deliver rows already counted lost | Valid | Gap G6 widened; asked in "Found again" |
| Gaps | 1 | N8.1 | Neon | The fake reporter's refusal of production settings is only prose | Invalid | No change |
| Gaps | 1 | N8.2 | Neon | The tables omit the typing note and the typed-keys note | Valid | The answers table completed |
| Gaps | 1 | N8.3 | Neon | The tables omit "Exit delay", "Task kills" and "Producer" | Valid | The answers table completed |
| Gaps | 1 | N8.4 | Neon | Decision 0007 still lists six platforms | Out of scope | Ticket 42 owns it |
| Gaps | 1 | N9.1 | Neon | No group: work after the writer's death, which replaces a confirmed statement | Valid | Asked in "Dead writer" |
| Gaps | 1 | N9.2 | Neon | No group: the closed-handle error with no run | Valid | Asked in "Closed handle" |
| Gaps | 1 | N9.3 | Neon | No group: the other halves of ticket 38's items | Valid in part | Asked in "Wrong call" |
| Gaps | 1 | N9.4 | Neon | No group: what the snapshot and the logs show | Valid | Stays Derived |
| Gaps | 1 | N9.5 | Neon | No group: defaults, shared roots, detection, the fake's component | Valid in part | Stays Derived |
| Gaps | 1 | N9.6 | Neon | No group: files, threads, limits, claims | Valid in part | Asked in "One push" |
| Gaps | 1 | N9.7 | Neon | No group: the wire, the layout, the receiver, the done check | Valid in part | Stays Derived |
| Gaps | 1 | N10-D1 | Neon | Hidden: tables with no columns; shared JSON values | Valid in part | Stays Derived |
| Gaps | 1 | N10-D2 | Neon | Hidden: `tenant=123`; empty extra levels | Valid | Asked in "Tenant shape" |
| Gaps | 1 | N10-D3 | Neon | Hidden: a value of only spaces | Valid in part | Stays Derived |
| Gaps | 1 | N10-D4 | Neon | Hidden: the byte limit refuses valid-looking settings | Valid | Asked in "Refusals" |
| Gaps | 1 | N10-D5 | Neon | Hidden: one large row can evict thousands | Valid in part | Asked in "Queue bytes" |
| Gaps | 1 | N10-D6 | Neon | Hidden: a file can stay open 6 minutes | Valid in part | Stays Derived |
| Gaps | 1 | N10-D7 | Neon | Hidden: a refusal sets `push_status` to ok; uncounted refusals; the shared wait | Valid in part | Asked in "Refused file" |
| Gaps | 1 | N10-D8 | Neon | Hidden: a clean end leaves a push behind | Valid | Asked in "Task's end" |
| Gaps | 1 | N10-D9 | Neon | Hidden: leftovers deleted before they are pushed; newer files first | Valid | Asked in "Root limit"; asked in "Oldest busy" |
| Gaps | 1 | N10-D10 | Neon | Hidden: seven choices in one; the float's exponent; 80-character names | Valid in part | Stays Derived |
| Gaps | 1 | N10-D11 | Neon | Hidden: `write(None, row)` does not raise; years outside 1 to 9999 | Valid | Asked in "Wrong call" |
| Gaps | 1 | N11.1 | Neon | A developer must guess: the lock and how it is inherited | Out of scope | Carried to ticket 42 |
| Gaps | 1 | N11.2 | Neon | A developer must guess: file names, and a delete that removes only one of file and log | Out of scope | Carried to ticket 42 |
| Gaps | 1 | N11.3 | Neon | A developer must guess: DuckDB's threads, memory and checkpoint size | Out of scope | Carried to ticket 42 |
| Gaps | 1 | N11.4a | Neon | A developer must guess: API names, the logger's name, the Rust host name | Out of scope | Carried to ticket 42 |
| Gaps | 1 | N11.4b | Neon | A developer must guess: a write with the wrong arguments | Valid | Asked in "Wrong call" |
| Gaps | 1 | N11.4c | Neon | A developer must guess: `oldest_queued_age` with an empty queue | Invalid | No change |
| Gaps | 2 | 1 | Neon | P9 asks settled things again; its option 2 is broken | Valid in part | Split: the refusals were confirmed in "Refusals", and the byte rule follows "Queue bytes" |
| Gaps | 2 | 2 | Neon | The closed-handle raise contradicts "Turned off" | Valid in part | Asked in "Closed handle" |
| Gaps | 2 | 3 | Neon | D9 hides two losses | Valid | Asked in "Own file" and "Open file" |
| Gaps | 2 | 4 | Neon | P2 leaves out openings, and its cost | Valid | Asked in "Task's end", which names openings |
| Gaps | 2 | 5 | Neon | P13 lacks two options | Valid | Both options were put in "Finer times" |
| Gaps | 2 | 6 | Neon | P12 says "as today" and drops items | Valid | "Wrong call" says what no rule covers |
| Gaps | 2 | 7 | Neon | P11 leaves out a dict with a bad key | Valid | Asked in "Tenant shape" |
| Gaps | 2 | 8 | Neon | P7 bundles busy files and failed deletes | Valid | Asked in "Oldest busy", with an option for each |
| Gaps | 2 | 9 | Neon | P1 misstates a cost and bundles sweeping | Valid | Asked in "Dead writer", with sweeping as an option of its own |
| Gaps | 2 | 10 | Neon | P3 omits refused and swept files | Valid | "Stuck delete" names refused files; `is_on_disk` changed so that a later run sees the rows |
| Gaps | 2 | 11 | Neon | P8 hides the run that ends first | Valid | Asked in "Refused file" |
| Gaps | 2 | 12 | Neon | Four map rows say "Yes" wrongly | Valid in part | Three keep their markers; that each run gives its oldest file was confirmed in "Queue order" |
| Gaps | 2 | 13 | Neon | D3 and D11 hide refusals; D7 lacks E3 | Valid | The refusals were confirmed in "Refusals"; a read fault during a push is stated as Derived |
| Gaps | 2 | 14 | Neon | E1, E4 and E7 are inexact | Valid | All three texts corrected; 39 is settled since |
| Gaps | 2 | 15 | Neon | S11's group; S10's scope | Valid in part | The gap list corrected |
| Hand-back | 1 | A1, N2 | Both | A failed batch that landed can leave two values for one keyed slot | Valid, high | `LandFailedRow` is gone. `Row.is_displaced` decides what is on disk, whatever order the triggers run in |
| Hand-back | 1 | A2 | Astra | A killed process's durable batch has no rule | Valid | `SweeperRecoversOpenFile` takes `batch_landed`, and `LandUnfinishedRow` follows; `FinishOpeningSealedFile` too, since round 2 |
| Hand-back | 1 | A3 | Astra | A file whose delete failed can be chosen again at once | Valid in part | `DiskLimits` says when it is tried again, as Derived. The rules say what a run may do, the guarantees what it must |
| Hand-back | 1 | A4 | Astra | Three statements lost their marker on presumed consent | Valid | Asked in "Three small", and confirmed |
| Hand-back | 1 | A-S1, N-S2, N7d | Both | `KeepWorkingFile` assumes that a working file does not hold the failed batch | Valid | The condition is gone, and the comment says that only two kinds of failure were tried |
| Hand-back | 1 | A-S2 | Astra | A hang while a swept file is opened to be counted is not represented | Valid in part | Stated in `BeginDeletingFile`, as Derived |
| Hand-back | 1 | N1 | Neon | A run can end before it counts a stuck delete | Valid, high | `Run.shutdown_limit_counted` orders the two rules |
| Hand-back | 1 | N3 | Neon | An empty leftover may lack `transect.producers` and get 500 for ever | Valid | `VersionedFileLayout` says what a file holds. Settled in round 3, by "Empty file" |
| Hand-back | 1 | N4a | Neon | The limit closes a second file while the first is being pushed | Valid | `needs_to_close_open_file_at_limit` waits until the attempt has ended, and since round 2 until none of the run's own files is being deleted |
| Hand-back | 1 | N4b | Neon | The limit closes an empty open file | Valid | `CloseOpenFile` and `FailCloseOpenFile` need a row on disk for the limit too, since round 2 |
| Hand-back | 1 | N5 | Neon | Counts depend on a fact the client cannot see | Valid in part | As A1: an older value keeps its status |
| Hand-back | 1 | N6 | Neon | An unrecovered leftover holds up the others at the root's limit | Valid in part | `is_first_leftover_in_line` looks at files that can be deleted |
| Hand-back | 1 | N7a, N7b, N7c, N7e1 | Neon | Four markers went without an answer, or were missing | Valid | Restored or added |
| Hand-back | 1 | N7e2 | Neon | The counter and warning texts leave out stuck deletes | Valid in part | Added |
| Hand-back | 1 | N7f | Neon | `LoudFailure` keeps a stale marker | Valid | Removed |
| Hand-back | 1 | N8.1, N8.2, N8.4 | Neon | A developer must guess: the recovering thread, when a file is opened, what "real bytes" measures | Valid; N8.2 in part | On ticket 42's list |
| Hand-back | 1 | N8.3 | Neon | Wrong numbers of arguments are unsettled | Valid in part | "Wrong call" covers them, except `write()` with no argument, which is on ticket 42's list |
| Hand-back | 1 | N-S1 | Neon | The checker was not run on the copy | Invalid as a defect | Both checks are under "Gates" |
| Hand-back | 1 | N-S3 | Neon | Not every older quotation was read again | Valid in part | A script matched all 200 extracted quotations; see "How it ran" |
| Hand-back | 2 | A1, N2 | Both | A killed run's durable batch is lost if an earlier run could not open the file | Valid | `FinishOpeningSealedFile` uses `batch_landed` as `SweeperRecoversOpenFile` does |
| Hand-back | 2 | A2, N5 | Both | A working file with only failed-but-landed rows never closes for size or the limit | Valid | `CloseOpenFile` and `FailCloseOpenFile` ask for a row on disk, and `DatabaseFile` says what "empty" means. Since round 3 the size is checked after each batch, stored or failed |
| Hand-back | 2 | N1 | Neon | While a run deletes its only closed file, its open file may close for the limit | Valid | `needs_to_close_open_file_at_limit` waits while one of the run's own files is being deleted |
| Hand-back | 2 | N3a | Neon | A recovered file without Transect's tables can be pushed later and gets 500 for ever | Valid | Stated as a cost then. Asked in "Empty file" since round 3: the tables are made when a file is opened, so no such file holds up later ones |
| Hand-back | 2 | N3b | Neon | `IgnoreLateOpenSuccess` says that nothing changes, but the log is gone | Valid in part | Its comment says so. No row of that file is lost; if it has no rows and no tables, N3a applies |
| Hand-back | 2 | N4 | Neon | A writer that dies drops a stuck batch that had landed | Valid | `DataWriterDiesUnexpectedly` lands it |
| Hand-back | 2 | N6a, N6b | Neon | Two markers are missing or too narrow | Valid | Restored on `swept_rows_lost`, widened on `lost_after_store` |
| Hand-back | 2 | N6c | Neon | The list of new Derived statements misses two | Valid | Added |
| Hand-back | 2 | T1 | The triager | `confirmed_position` can follow a row the run does not know is on disk | Valid | `highest_position` reads the rows the run stored. Before this ticket it read `on_disk_rows`, which held the same rows whenever a file could be confirmed |
| Hand-back | 2 | T2, T3 | The triager | A comment on closing was wrong, and nothing said what "empty" means | Valid | Both corrected |
| Hand-back | 2 | N-S1 | Neon | The gates were not run on the copy | Invalid as a defect | They are under "Gates" |
| Hand-back | 2 | A-S, N-S2 | Both | The quotations were not checked again, nor (Astra) the measurements | Valid in part | A limit of the review |
| Hand-back | 3 | 1 | Neon | The cost of a file without Transect's tables was called accepted, though no answer accepts it, and its run's later files can be lost | Valid | Asked in "Empty file". The option chosen, making the tables when the file is opened, is the author's, and the triager checked it. A file with those tables, no rows and no producer row breaks no rule of the layout (tickets 43 and 45), so a receiver stores and confirms it (`HandOver`). Out of scope: that the process slows down, which is ticket 43's "Stuck file". Invalid: that its removal at the limit is not specified |
| Hand-back | 3 | 2 | Neon | A file with only rows of a failed store can stay open past both limits, and three texts disagree on it | Valid | The size is checked after each batch, stored or failed, as Derived. `file_age_reached`, `FileClosing` and `FailBatch` corrected, and a marker added in `CloseOpenFile` |
| Hand-back | 3 | 3 | Neon | `FinishOpeningSealedFile` reads the file before a batch has landed in it | Valid, no harm found | Its last check asks for `batch_landed` too |
| Hand-back | 3 | 4 | Neon | Four statements here are incomplete or too broad | Valid; the one on N3b in part | Corrected |
| Hand-back | 3 | S1 | Neon | The gates were not run on the copy | Invalid as a defect | They are under "Gates" |
| Hand-back | 3 | S2 | Neon | Whether `highest_position` is as before this ticket | Valid | Row T1 above corrected |
| Hand-back | 3 | T4 | The triager | A process killed before a file's first commit leaves a file with no log, which looks closed cleanly | Out of scope | Nothing waits behind it and it holds no rows. On ticket 42's list, above |

### Gates

- Baseline: `just check` on the untouched worktree at `0902c4d` ended "All checks passed and the worktree is unchanged."
- After the work: `just check-specs` and `just analyse-specs` report "no diagnostics and no findings", and `just check` ended "All checks passed and the worktree is unchanged." The same three ran again after the sorting of 2026-12-14, which changed only this hand-back, with the same results.
- `just initialize` and `just install-allium` succeeded before the baseline, as authorised. A fresh worktree needs both.
- A pass does not prove meaning: the checker is lenient. Every rule the trace uses was read again after the first version of the change, and the rules the later rounds of fixes touched were read again after each.
- The register keeps its two Product entries, and the handbook's count is 15 open questions, which is what the specification holds.
- No code was added. `ai_tmp/`, which holds the reviews, the triage and the working files, is ignored and not committed.
