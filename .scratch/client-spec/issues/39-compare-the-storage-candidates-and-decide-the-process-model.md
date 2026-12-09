# 39: Compare the storage candidates and decide the process model

**Status:** handed back on 2026-12-09 (UTC): the comparison written, the maintainer's answers recorded and carried into the specification, reviewed at three key moments, no code; not pushed

**Blocked by:** tickets 34, 35, 36 and 37, whose measurements it compares, and ticket 38, which edits the same specification first.

**Recommended agent:** Claude Code, Fable 5.2 (`claude-fable-5-2`), high effort. It needs `AskUserQuestion`.

**What to build:** One fair comparison of the four storage candidates, and then the maintainer's decisions. The maintainer decides how a parent and its subprocess tasks share Transect, what happens to rows when a process ends, and which engine stores them. The specification carries the answers as rules. The engine and the layout are decided together because each limits the other.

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
- `STORAGE-MEASUREMENTS.md`, beside `CONTEXT.md`, and the research files of tickets 34 to 37.
- Tickets 03 and 08, ticket 11's answers 13a and 13b, and ticket 38's hand-back, for what the MVP supports and what it settled.
- `research/17-platform-facts.md` (P10, P11), `research/12-hand-over-confirmation-and-purge.md` (open question 8), `research/16-client-shape-and-failure-posture.md` (G1 to G7 and D1 to D4), and `research/27-a-bundled-duckdb-isolated-from-the-hosts.md` (sections 4 and 8, and section 2.2 if ticket 38 put Rust hosts in the MVP).
- Decision 0007, on platforms.

**First, compare.** Write `research/39-comparing-the-storage-candidates.md` before putting any question:

- Check that the four sets of results are alike: the same protocol, machine, image, fixture hashes and durability levels, and controls that agree within 20%. Where they do not, ask the maintainer to have the ticket that owns the measurement run it again in its kept worktree, where the rule for the code applies, and read the new result from that ticket's research file. Otherwise mark the cell "Not comparable". This ticket runs no measurement itself.
- Put the results in one table, one row per measurement and one column per candidate, with what each result does not show. Then say what each candidate costs a task that lasts under a second, a process that runs for minutes, and the parent.
- Set rove's results beside them as background only: its rows, its access pattern and its way of feeding DuckDB were different.

**What to put to the maintainer, in this order:**

1. **Facts about the first application.** `CONTEXT.md` records how many tasks run at once, how long they last, how many rows they write, and that the application uses DuckDB itself. Ask the rest: how long a task's exit may be delayed, what kills a task, whether it runs in a container, and whether the disk outlives the parent.
2. **Layout and engine together.** Compare at least these layouts, each with the four candidates, and recommend one pair from the comparison:
   - each process has its own location and pushes its own rows;
   - each process has its own location, and the parent pushes what finished tasks left;
   - one shared owner, the parent, receives rows from the tasks and alone stores and pushes them.

   For each, say who owns the queue, the data writer, the location and the push, which run a task's rows belong to, and how a table that a task declares reaches the process that stores its rows. Say what happens to rows when a task exits, when a task is killed, and when the parent dies first and is started again. Say where each loss is counted and who can read that count after a task has gone. Say whether a write still never fails and never blocks, and how the layout answers open questions 1 and 17.
   - For the engine, also say what it does to decision 0007's six targets: research 27 reports that DuckDB has deprecated x86_64 macOS and publishes no musl wheel. Say too what a stored row survives at the two durability levels measured, the process being killed or also the machine losing power, and what that costs a short task. `KilledProcessLosesUncounted` says what is lost before a row is stored, and not what a stored row survives.
3. **What counts as a forked child.** The specification says a process "made by forking one in which a confluence existed", "Fixed for the life of the process". Starting a subprocess can fork first, so the words can be read to refuse a task. In ticket 11 the maintainer chose "Confirm as written", which left this unsaid. Put the exact new wording.
4. **How a task gets its location.** Who names it, and what keeps two tasks from being given the same one. Then put open question 35: its "Until decided" behaviour refuses a production establish that names no location, so the maintainer accepts it for the MVP or changes it to fit the answer.
5. **The end of establish.** The limit on the wait for the batch in hand; what becomes of an unfinished batch, the run, the data writer and the claim; and whether the end also waits for the queues, by default or by choice. "Nothing waits for the queues" was settled for long-lived hosts. Short tasks are a changed fact, and a reason to ask again. Include a process stopped by `SIGTERM`, where a Python `with` block does not end by default. Ticket 40 decides whether the end also tries a push, within this limit: say so when the limit is put.
6. **Leftovers and the size limit.** What finds, pushes and deletes a finished or killed task's database, and what happens to one that cannot be opened. Whether the limit is per location or for all of them together, its default, and what it measures when deleting rows does not shrink a file. What a failed purge does: ticket 11 found no rule for it.

**Carry without asking again:** the maintainer's answer on keyed state across processes (`CONTEXT.md`). The client promises no order between processes. Quote the rest of the answer; do not turn it into a stricter rule.

Carry ticket 38's answers too. If the layout or the engine chosen here cannot keep one of them, such as how a row's size is measured or a value it says fits a column, put that one to the maintainer again and record the later answer. If ticket 38 put keyed state tables in the MVP, say in the comparison, and again when the engine is put to the maintainer, that tickets 34 to 37 measured time series rows only, so replacing a row by key is not measured for any candidate.

**What the specification must hold afterwards:** rules, not only "Settled" text, for the layout, the end of establish, leftovers, and removal at the size limit. Scope, Excludes and `OneWriterProcessPerInstance` must agree with them. The leftover rules say which process, if any, may push and purge a run whose process has gone. The push itself gets its rules in ticket 40. The on-disk form stays private, so the engine is recorded in this ticket's hand-back, and ticket 42 puts it in the decision record.

**Out of scope:** when a push happens, its format and its retries (ticket 40); support for forked workers (ticket 08); any dependency or code.

**Adversarial review:** Follow `REVIEW.md` at three key moments: once the comparison is written and before any question is put, once the answers are recorded and before the specification changes, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. At the first key moment: does the comparison treat the four candidates alike, does each cell match its research file, and does the recommendation follow from the table?
2. Trace a task that exits, one that is killed, a parent that dies first, and a restart. Is any stored row left with no process to push it? Is any row lost uncounted while its process lives, or counted twice?
3. Can a subprocess task establish under the new wording, and is a forked child still refused?
4. Can the end of establish take longer than its stated limit?
5. Can the databases of many short tasks together grow without limit?
6. Does every change match a recorded answer, and is anything filled in marked "Derived"?

**Acceptance criteria:**

- [x] Every owned question is answered by the maintainer, verbatim in the hand-back
- [x] The comparison is written and reviewed before any question is put, and every cell has a result or says why not
- [x] The rules model each answer, and no owned question is left half-settled
- [x] The wording separates a subprocess from a forked child
- [x] The hand-back names the engine, how it is linked, the reason, and any target in decision 0007 it puts at risk
- [x] The glossary, the count of open questions and every comment that cites a removed question are updated
- [x] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [x] Neon and Astra both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] No code and no dependency is added

## Hand-back

### The questions and the maintainer's answers, verbatim

All were answered on 2026-12-08. "(Recommended)" is part of the label the maintainer was shown.

#### Dialog answered 2026-12-08 20:30 UTC

**Exit delay.** When a task finishes its work, how long may Transect delay its exit so that rows still in memory reach the local disk? For scale: SQLite stored 100,000 rows in about 75 ms on your Mac, or about 620 ms start to finish with 8 such tasks at once, Python start-up and parsing included.

- Answer: "Looking at prior art from comparable clients, frameworks, and systems, what is considered best practice?"

**Task kills.** What stops your tasks before they finish on their own? Choose all that happen. By default SIGTERM ends a Python process without running the end of a `with` block, so to Transect it looks like a kill unless your code handles it.

- Answer: "Rarely stopped early, Platform or memory kills"

**Environment.** Where do the parent and its tasks run, and what disk do they share? SQLite's fast mode needs a local disk and does not work over a network file system such as NFS.

- Answer: "One container, local disk"
- The option's description: The parent and its tasks share one container and its local disk or a local volume.

**Parent disk.** If the parent dies, is the local disk still there when it starts again? This decides whether rows left on disk can be recovered after a crash.

- Answer: "Wiped with the parent"
- The option's description: The container or pod goes and its disk goes too. Rows not yet pushed are lost.


#### Dialog answered 2026-12-08 20:44 UTC

**Exit wait.** You asked what is best practice for the wait at exit. Comparable clients flush what is queued when they shut down, wait only up to a limit, and mostly let you change it: tracing-appender about 1 second (fixed), Sentry 2, Datadog 5, OpenTelemetry Rust 5, OpenTelemetry Python 30. OpenTelemetry's stated reason is that a client "has to flush data to prevent information loss" and should support a "user-configurable timeout". Today our specification throws queued rows away at the end. What should Transect do?

- Answer: "Flush, up to 2 seconds (Recommended)"
- The option's description: Same reason as OpenTelemetry's, and it fits: a short task may have all its rows still in memory when it ends. Other clients wait on the network; storing to local disk normally takes milliseconds, so 2 seconds is only for a slow disk or a burst.
- Its preview:

  ```text
  with confluence.establish(...):  # block ends

  1. New writes stop being accepted
  2. Queued rows are stored on local disk
  3. Normal case: done in milliseconds
  4. At 2 s: rows not stored are dropped,
     counted as lost at shutdown and logged

  Configurable. The 2 s covers everything the
  end does, including any last push that
  ticket 40 may add.
  ```

**Layout.** How should the parent and its tasks share Transect? Your disk goes when the parent does, so any row not yet pushed by then is lost. That favours pushing early. In every choice a write never fails or blocks the caller, and a task's own loss counters go when it exits, leaving only its logs.

- Answer: "All push, parent sweeps (Recommended)"
- Notes: "we can go this route for now if it helps to simplify things, but later on, I'd like to move towards a model where there's only one database, one Pusher, one writer to the database, and all of the other processes, whether it be parent processes or child processes, all push via inter-process communication queues to the writer, but this can happen after the mvp."
- The option's description: Each process has its own database and pushes it while it runs. The parent also pushes what finished or killed tasks left. Long tasks deliver as they go, so the least is at risk if the container dies. Cost: every task needs the receiver's address and runs a push loop, whose cost was not measured.
- Its preview:

  ```text
  parent  -> own database -> receiver
  task 1  -> own database -> receiver
  task 2  -> own database -> receiver
  parent also pushes finished tasks' databases

  One rule: only the process holding a
  database's lock may open, push or clear it.

  Short task exits: parent pushes the rest
  Long task:        pushes as it runs
  Task killed:      parent pushes stored rows
  Parent dies:      tasks go on if they live;
                    disk gone = unpushed lost
  Run and tables:   each process keeps its own
  Many processes per container: yes,
    one per database (questions 1 and 17)
  ```

**Engine.** Which engine should store the rows on local disk? All four kept every finished commit in 20 of 20 kills per platform. Only time series rows were measured: replacing a row by key, which your keyed state tables need, was measured for none of them.

- Answer: "DuckDB, bundled"
- Notes: "let's go with DuckDB.  Having the writer pull many records off the queue and batching writes will help to improve efficiency.  Having the writer be in a separate independent thread or even process will reduce its impact on the host's processes.  Disk space is a significant concern.  Also, with this strategy, DuckDB makes it very easy and first-class to just push the whole entire database file to the collector (as one option),  duckDB also has better support for Apache Arrow than SQLite does. So we could also push Arrow to the collector."
- The option's description: Small files and keyed replacement built in. Costs: 90 threads in each task by default on an 18-CPU Mac, more memory, a 19 to 21 MiB wheel, and Intel macOS and musl builds at risk. It ran beside your duckdb 1.2.2 without errors.
- Its preview:

  ```text
                       macOS     Linux
  Store 1 row          14 ms     19 ms
  Store 100,000 rows   169 ms    293 ms
  8 tasks at once      353 ms    658 ms
  Read 100,000 rows    no fair figure
  Disk, 100,000 rows   5.8 MiB
  Wheel                19 to 21 MiB
  Threads per task     90 by default
  Keyed rows           built in (not measured)
  (it also syncs each commit; others do not)
  ```

**Durability.** Once a row is stored, what must it survive? You said the disk goes when the parent does, so surviving a power cut would rarely help you. Syncing every commit took SQLite from 69 ms to 452 ms for 100,000 rows on macOS.

- Answer: "A killed process (Recommended)"
- The option's description: Fast, and it matches a disk that is thrown away. The latest stored rows can be lost if the whole machine loses power.


#### Dialog answered 2026-12-08 22:14 UTC

**Platforms.** DuckDB puts some of the six planned release platforms at risk. DuckDB 2.0 marks Intel macOS as deprecated and drops it in 2.1. musl Linux (Alpine) needs extra packaging, and DuckDB says some workloads can run more than 5 times slower there. ARM Linux needs a C++ cross-compiler. Which platforms must the MVP support?

- Answer: "For macOS only Apple silicon is needed. For linux, what is common for containers running on google cloud GKE? How about chainguards wolfi-base?"

**Fork wording.** The specification refuses production use in a process "made by forking one in which a confluence existed". Starting a subprocess can fork first and then load a new program, so those words could be read to refuse your tasks. Which wording should replace them?

- Answer: "Copied memory is the test (Recommended)"
- The option's description: A process is a forked child only if it still runs on a copy of the parent's memory, which is what makes a fork unsafe. Your subprocess tasks are allowed. Forked workers stay refused.
- Its preview:

  ```text
  -- True in a process made by forking one in
  -- which a confluence existed, while it still
  -- runs on the copy of that process's memory.
  -- A process that has started a new program,
  -- as a subprocess does, is not a forked
  -- child, even if it was forked first.
  fork_child: Boolean
  ```

**Task folder.** Every process needs its own database. Who picks the folder for it, so that two tasks never share one?

- Answer: "One root, Transect picks (Recommended)"
- The option's description: Everyone passes the same root folder and Transect makes a new folder inside it for each run, named by its unique run id. Your code never invents paths, and the parent knows where to look for leftovers.
- Its preview:

  ```text
  # parent (names are placeholders)
  Production(location="/var/transect", sweep=True)

  # every task: the same root
  Production(location="/var/transect")

  # on disk
  /var/transect/<parent run id>/
  /var/transect/<task 1 run id>/
  /var/transect/<task 2 run id>/
  ```

**Location.** Should production require a location, and should the fake reporter used in tests refuse one? You leaned towards both earlier. Today's interim rule refuses production without a location, and ignores a location given to a fake.

- Answer: "Required, and refused (Recommended)"
- Notes: "Yes, and it should be the case that fake doesn't even have a location param/attribute."
- The option's description: Matches your leaning. Both mistakes are caught by the type checker and also fail loudly at run time.
- Its preview:

  ```text
  Production(location="/var/transect")  # fine
  Production()                          # error
  Fake()                                # fine
  Fake(location="/var/transect")        # error
  ```


#### Dialog answered 2026-12-08 22:20 UTC

**Stuck write.** At exit Transect waits up to 2 seconds. If a disk write is still stuck then, the `with` block returns anyway, as you settled earlier. What should happen to that unfinished batch and to the lock on the database?

- Answer: "Count it lost, keep the lock (Recommended)"
- The option's description: The batch is counted as lost at shutdown. The lock stays until the stuck write stops or the process ends, so nobody else touches a database still in use. If the write succeeds after all, those rows may still be delivered although they were counted as lost.
- Its preview:

  ```text
  At 2 s, with a write still stuck:
  - with block returns; the run has ended
  - unfinished batch and anything still
    queued: counted lost at shutdown, once
  - writer takes no new work
  - lock kept until the writer stops or the
    process ends; then the parent can sweep
  ```

**SIGTERM.** When a container is stopped, SIGTERM normally goes only to its main process. By default Python then ends at once, without reaching the end of the `with` block, so rows in memory are lost uncounted. Should Transect handle SIGTERM itself?

- Answer: "No, document it (Recommended)"
- The option's description: Transect never touches your signal handling. The documentation shows a few lines that turn SIGTERM into a normal exit, so the flush runs. For you this matters most in the parent, because the disk goes with the container.
- Its preview:

  ```text
  # in the application, not in Transect
  def stop(signum, frame):
      raise SystemExit(0)
  signal.signal(signal.SIGTERM, stop)

  with confluence.establish(...):
      run_tasks()   # SIGTERM now ends the
                    # block normally
  ```

**Leftovers.** When should the parent look for databases that finished or killed tasks left behind? It takes a database's lock first, so it skips live tasks, and it deletes a database only once the receiver has confirmed its rows.

- Answer: "At start and while running (Recommended)"
- The option's description: Finished tasks' rows go out soon after each task ends, which matters because your disk goes with the parent. It also covers a crashed parent's own database when the disk does survive. How often is a build detail.
- Its preview:

  ```text
  Parent starts:  check the root folder
  While running:  check again regularly
  For each folder:
    locked     -> live task, skip
    not locked -> take lock, push its rows
                  under its own run id,
                  delete once confirmed
  No parent: folders stay until one starts
  ```

**Damaged file.** What should the parent do with a leftover database it cannot open, for example a damaged one? Nobody can tell how many rows were inside.

- Answer: "Log, count and delete (Recommended)"
- The option's description: A warning names the file, and one unreadable database is counted. It frees the disk, which you said is a concern. The evidence is gone.
- Its preview:

  ```text
  WARNING unreadable database <run id>: <reason>
  unreadable_databases = 1
  folder deleted
  ```


#### Dialog answered 2026-12-08 22:31 UTC

**Disk limit.** How much local disk may Transect use? Each live process limits its own database. The parent also removes the oldest leftover databases when all of them together pass a total. Removed rows are counted and logged. For scale: 100,000 rows take about 6 MiB in DuckDB, plus a log that reached 16 MiB.

- Answer: "100 MiB each, 1,000 total"
- The first option, "50 MiB each, 500 total (Recommended)", was not chosen. Its description ended: "Both are configurable." The other options did not say whether theirs were.
- The option's description: Survives a longer receiver outage. May be too much for a small container's disk allowance.

**Measure.** Deleting old rows from a DuckDB file frees space inside it, but usually does not make the file smaller. What should the disk limit measure, so that reaching it does not delete more than it needs to?

- Answer: "Space in use, plus the log (Recommended)"
- The option's description: Freed space inside the file does not count, because new rows should reuse it. The file should then stop growing near the limit. Our test did not prove that, so the build must check it.
- Its preview:

  ```text
  counted:      blocks holding rows + log
  not counted:  free blocks inside the file
  at the limit: remove oldest unconfirmed rows,
                count them, reuse their space
  risk:         the real file can be somewhat
                larger than the limit
  ```

**Failed delete.** After the receiver confirms rows, Transect deletes them locally. What should happen if that delete fails? No data is lost, because the receiver already has the rows.

- Answer: "option 1, warn and try again later.  To help make it faster, simpler, and less likely to experience conflict, should we have the writer/publisher create a new versioned table, schema, or catalog (database) at each publish checkpoint? e.g. right before a publish a new catalog is created writes are then directed to it. Once all transactions have completed against the prior it is published, confirmed, and then deleted. What do you think?  For the MVP, what would be the most simple, correct, and easy to implement option?  After the MVP, we can look at benchmarking and exploring other options."
- The answer names option 1, "Warn and try again later (Recommended)". Its description: New rows keep being stored. The warning is logged once at the start, then as a total. If deletes keep failing, the disk limit may not hold.

**Row size.** Earlier you chose to measure a row's size as its encoded size, once the formats are known. Should that and the default maximum row size be settled now, or in ticket 40, which picks the format sent to the receiver?

- Answer: "In ticket 40 (Recommended)"
- The option's description: You may push Arrow or whole database files, and the format sent is the better thing to measure. Ticket 40 is next, so planning does not wait longer.


#### Dialog answered 2026-12-08 22:36 UTC

**New files.** You asked about starting a new database at each publish. I think it is the simplest correct option for the MVP, if each one is its own file (DuckDB can attach a second file as a catalog). A closed file can then be treated just like a finished task's leftover database: push it, get it confirmed, delete it. That is one code path instead of two. A table or schema inside one file would not reliably give disk space back. We have not measured switching files. Which should the MVP use?

- Answer: "New file per publish (Recommended)"
- The option's description: Your idea. Deleting a file really frees the disk, so the limit can count real bytes, which replaces your "space in use" answer. Costs: opening a file took 9 to 15 ms, on the writer's thread; at the disk limit a whole file of rows goes at once, counted; and keyed rows are replaced only within a file.
- Its preview:

  ```text
  writer -> file 3 (open)
            file 2 (closed) -> push -> confirm
                            -> delete file
  leftovers from a task: same path

  Disk limit: real bytes on disk. At the limit
    the oldest closed file goes, rows counted
  Failed delete: warn, try again later
  Keyed rows: job 7 "queued" in file 2 and
    "done" in file 3 are both sent; the
    receiver keeps the higher position
  When to switch files: ticket 40
  ```

**Linux.** You asked what is common on GKE, and about Chainguard's wolfi-base. From general knowledge, not looked up today: most GKE nodes are x86_64, with ARM nodes (Axion) also offered. Most images, such as Debian, Ubuntu and distroless, use glibc. Wolfi uses glibc too, so it needs no musl build. Alpine is the common musl one. wolfi-base is very small and may lack the C++ library DuckDB needs, so we would build that into the wheel or test for it. Which Linux builds must the MVP have, beside Apple silicon?

- Answer: "glibc, x86_64 and ARM (Recommended)"
- The option's description: Covers ordinary GKE images and Wolfi on both kinds of node. The wheel must import and store a row on a plain wolfi-base with Python added. Alpine waits until after the MVP. ARM needs a C++ cross-compiler or an ARM build machine.

### What the answers settle, and the change to make from them

This was written before the specification changed. "Derived" marks what no answer covers.

**The later answer wins.** "New file per publish" was chosen after "Space in use, plus the log", and its option says that it replaces that answer: the limit counts real bytes on disk. "Failed delete" was answered with option 1 and a question, which "New files" took up. "Platforms" was answered with Apple silicon only for macOS and a question, which "Linux" took up. "Exit delay" was answered with a question, which "Exit wait" took up.

**Layout (open questions 1 and 17, removed).**

- Each process has its own run, queue, data writer and database files, keeps its own data writer alive, and pushes its own rows while it runs. Many processes may do this in one container.
- A host names a root folder. Each production run gets its own location inside it, made from its run id. Two live runs never share one, so a second establish on the same root is normal and is not refused.
- A run may be established to sweep. Derived: sweeping is off unless asked for, and several sweeping runs may share a root, because each takes a location's claim before it touches it.
- Only the holder of a location's claim may open, push or delete what is in it. Derived: a claim belongs to a run, not to its process, so a later run in the same process respects it too.
- Derived: establish succeeds only once it has made its location and holds the claim on it. If a sweeping run claims or removes the new folder in between, establish starts again with a new run id, and does not fail for that. The rules can treat both as one step.

**Files.**

- The data writer stores into one open file. From time to time it closes that file and opens a new one; ticket 40 decides when. Closed files are pushed, and one is deleted once every stored row in it is confirmed.
- Derived: the data writer takes queued rows oldest first and stores a batch in one file. Each file of a run then holds higher positions than the file before it.
- Derived: a run's files are pushed and confirmed oldest first. The next file waits until the one before it is confirmed, deleted or found unreadable. One confirmed position for each run then stays correct.
- Derived: a confirmation above the highest position pushed so far is refused, and changes nothing. Ticket 40 may change how confirmation works.
- Derived: the open file is closed when establish ends, inside the limit below, and when the data writer dies. Pushing, deleting and sweeping go on after the data writer has died. This replaces "nothing is purged once it has stopped", which was written for rows in one database.
- A keyed value replaces an earlier one only within the same file. Values in different files are all sent, and the receiver keeps the one with the higher position. Derived: "higher" compares positions within one run only.
- Between processes the client promises no order. The maintainer's answer, from `CONTEXT.md`: "We are not trying to solve ordering problems across processes, at least not to that degree. It should be on the user to model their usage correctly to avoid that, e.g. if the parent is marking the "queued" status then the parent should also hanle "done." Overall state tables should not be used for that use case."
- If a confirmed file cannot be deleted, the client warns and tries again later. Derived: rows go on being stored meanwhile.

**The end of establish (open question 26, removed; ticket 03's subject).**

- Writes stop, queued rows are stored, and the whole end takes at most the limit: 2 seconds by default, configurable. A push that ticket 40 may add is inside it.
- Derived: the limit is set beside the queue limit and must be above zero. It is elapsed time, not the client's clock, which can stand still.
- At the limit, every row still queued or in the unfinished batch is counted once as lost at shutdown, the run ends, and the data writer takes no new work. If the stuck write succeeds after all, its rows may still be delivered.
- Derived: whether the stuck write later succeeds or fails, the run's own counters and log totals do not change.
- The claim is kept until the writer has stopped or the process has ended. Derived: also until a push, a delete or the closing of a file in progress there has stopped.
- Derived: a sweeping run starts no new sweeping once its end begins, and its end also returns at the limit. It keeps its claim on a swept location until the work in progress there has stopped or the process has ended.
- Derived: nothing is passed from a run to whoever sweeps it, beyond its files. A sweeping run's count of rows lost from swept runs is the number of rows in the files it removed, as far as it knows unconfirmed. It can include a row the source run had already counted as lost at shutdown, or one already delivered. It is a separate counter, so each run's own counters still count a loss once.
- Transect installs no signal handler. The documentation shows how a host turns `SIGTERM` into a normal exit.

**Leftovers (open question 6, removed).**

- A sweeping run looks at start and regularly while it runs. It takes each unclaimed location, pushes its files under their own run id, and deletes them once confirmed. This covers a finished task, a killed task and an earlier parent.
- Derived: if the last file was never closed, because of a kill or a stuck write, the sweeping run recovers it and treats it as closed. Rows that a killed process had not stored hold nothing back.
- A file that cannot be opened is logged as a warning, counted as one unreadable database, and deleted. Derived: this goes file by file, not by folder, because "Damaged file" was answered when a run had one database. Files beside it that can be read are still pushed. The count goes up when a run finds the file unreadable, whether or not the delete then works, so a later run that finds it again counts it too.
- Derived: the same applies to a live run's own closed file. That run knows which rows it stored there, so it also counts the unconfirmed ones as lost for their tables, when it finds the file unreadable. Waiting until the file was deleted could make them look delivered, because later files may be confirmed first.
- Derived: a location with no database file left is removed by whoever holds its claim, once its run has ended or its process has gone. A sweeping run may claim an empty folder for this. This also clears a folder left by a process that was killed while starting.
- Derived: each file carries the definitions of the tables whose rows it holds, so a swept hand-over offers only those. Ticket 40 owns what a hand-over carries.
- Derived: a sweeping run touches only folders named by a run id, and in them only Transect's own files.
- With no sweeping run, leftovers stay where they are.

**The size limit (open question 8, removed).**

- 100 MiB for each live run and 1,000 MiB for the root, counted in real bytes on disk.
- Derived: both are configurable, beside the queue limit, and must be above zero. The chosen option does not say so. Neither limit has to be larger than the other, and a run that does not sweep ignores the root's.
- At its own limit a run deletes its oldest closed file, and the unconfirmed rows in it are counted as lost for their tables and logged. Derived: it checks after each stored batch and repeats until it is at or under the limit. If it has no closed file it can delete, it closes the open one first.
- Above the root's limit, a sweeping run deletes the oldest leftover files. Derived: the oldest run goes first, by run id, and within a run its oldest file.
- Derived: each sweeping run applies the total it was given. Live runs' bytes count towards it, but it never deletes a live run's files, or any in a location that another run still claims. So with more than ten live runs at their limit the total can pass 1,000 MiB, and with ten, leftovers may be deleted before they are pushed.
- Derived: confirmed rows in a file deleted at a limit are purged, not lost.
- Derived: rows removed at a limit are counted as lost when their file has gone. A confirmation that arrives later changes no counter.
- Derived: deleting a file is one step, which succeeds or fails, and none is made once the run's shutdown limit has passed. If a stuck disk lets a delete through after that, the ended run counts nothing for it.
- Derived: a file that is being pushed, or that cannot be deleted, is passed over for the next oldest, and tried again later. Files being pushed can hold the disk above a limit until their pushes stop. If deletes keep failing, the disk can grow past both limits, and that is accepted. The option chosen in "Failed delete" was shown with the words "If deletes keep failing, the disk limit may not hold."

**Counters and log records.** All Derived, except that an unreadable file is warned about and counted, that removed rows are counted and logged, and that failed deletes are logged at the start and then as a total.

- Each table gets one new counter and one new kind of failure, for rows lost after they were stored. It covers a run's own disk limit and its own unreadable files, and is logged like every other loss: the first at once, then the total.
- Each run gets two run-wide counters: unreadable databases, and rows lost from swept runs. A swept run's losses never go in the sweeping run's table counters, because it may not have declared those tables. No counter of a run changes after it has ended, and a confirmation that arrives then changes nothing.
- A swept file deleted at the root's limit gets one warning, with the source run, the tables and the number of rows lost. If it cannot be read, it is counted as an unreadable database instead.
- An unreadable file gets one warning, which names the file by its run id and sequence, and gives the reason. Failed deletes are logged as the option chosen in "Failed delete" says: one warning at the first, then the total when the run ends. One such pair covers all of a run's failed deletes, and the count is not in the diagnostics snapshot.

**For writing the rules.** All Derived.

- A database file is an entity of its own: open, closed or deleted. A hand-over offers the rows of a run's oldest closed file that is not yet confirmed.
- A row counted as lost at shutdown keeps that status. A separate flag says that it reached the disk after all, and such a row may be offered. A keyed value that lands late has replaced the older one in its file.
- The rows and counters of a run describe what that run saw. A sweeping run changes the files and its own counters, never the source run's rows or counters, so the counting invariants still hold.
- A row lost after it was stored still counts in its table's `stored`.
- `is_superseded`, `StoreRow`, `OneStoredValuePerSlot` and `LatestValuePerKey` apply within one file. `has_newer_value` goes, because it would stop a confirmed file from being deleted.
- A claim is separate from a run's status, so it can outlast the run and can cover a swept location.

**Location and reporter (open question 35, removed).** A production establish names a location. A fake reporter has no location parameter or attribute at all. A production reporter with no location, and a fake one given a location, also fail loudly at run time. Derived: establish is then two events, one for each reporter, and only the production one carries a location and whether to sweep.

**Forked child.** The wording of the chosen preview replaces the old comment.

**Durability.** A stored row survives its process being killed. It is not promised to survive power loss.

**Left to ticket 40:** open question 21 and the default maximum row size in 16, by the answer "In ticket 40"; when a file is closed while a run goes on (Derived: well below 100 MiB, or a run at its limit loses all its stored rows at once); how confirmation works, including what happens when the receiver keeps refusing a run's oldest file; how long a push may take and how many may run at once, because a file being pushed is passed over at a disk limit; what a push sends (whole database files and Arrow are both options the maintainer named); the last position of a killed run; and whether the end of establish pushes. The last matters most in the parent: the maintainer's disk goes with the parent, so a row not pushed by then is lost.

**For ticket 42, the decision record:**

- **Engine:** DuckDB, bundled into the extension module, as ticket 34 measured it. The maintainer's reasons are in the notes to "Engine": disk space, batched writes, pushing whole database files, and Arrow support.
- **The comparison had recommended SQLite.** Its measurements stand, and so do DuckDB's costs in it. Derived, from the maintainer's wish to limit the effect on the host: run DuckDB with few threads and a memory cap. A lower `async_threads` was not measured.
- **Platforms for the MVP:** Apple silicon macOS, and glibc Linux on x86_64 and aarch64. The wheel must import and store a row on plain `wolfi-base` with Python added. This narrows decision 0007's six targets: x86_64 macOS is not needed, and both musl targets wait until after the MVP. At risk among those kept: aarch64 Linux, which needs a C++ cross-compiler or an ARM builder.
- **Not measured:** switching files, replacing a row by key, and DuckDB with a push loop in each task.
- **After the MVP:** the maintainer wants one database, one writer and one pusher, with every other process sending rows to it. Nothing here may close that off.

### How it ran

- The maintainer asked on 2026-12-08 for a "similar process to the others": one remote Antigravity session, with Gemini models. Gemini 4 Neon (xhigh) drafted the comparison, the questions and the specification change there. Claude Opus 5.5 on the Mac directed it, revised the recommendation, put the questions and wrote the plan above.
- The ticket recommends Claude Code with Fable 5.2. The maintainer's request replaced that.
- No measurement was run. One small check of how SQLite keeps `-0.0` is described in the comparison.
- **Comparable cited.** "Exit wait" cites OpenTelemetry's stated reason for flushing at shutdown, from `research/16-client-shape-and-failure-posture.md`. It fits: a short task may end with all its rows still in memory. The other clients' limits inform the 2 seconds and do not justify it. Sentry's 2 seconds is recorded there for its Rust client.
- The "Linux" question's account of GKE and Wolfi came from the agent's general knowledge and was not looked up. Check it before relying on it.

### Points to know

- If files that cannot be deleted fill a run's whole disk limit, each newer file may be deleted once it is closed, perhaps before it is pushed. The maintainer was told on 2026-12-08 and has not asked for a change.
- Ticket 40 must bound how long a push may run and how many run at once, because a file being pushed is not deleted at a disk limit.
- The default queue of 10,000 rows (ticket 38) with tasks of 100,000 rows or more: a task that writes faster than DuckDB stores loses rows, counted. Nothing measured this.

### Review

Three key moments, 65 findings: 63 valid, 2 valid in part. "C" is a conformance finding and "B" a breakage finding.

- **Conformance:** Codex with `gpt-6-astra`, high effort, in a read-only sandbox.
- **Breakage:** `agy` with `gemini-4-neon-high`, fenced in default mode with writes denied. The evidence of its model is the flag.
- **Why these tools:** the ticket names both. Each ran on a copy outside the worktree, and the copies were unchanged afterwards.
- **Same model family:** Neon also drafted the work, at a higher effort and in another session.
- **Triage:** three separate Claude Opus 5.5 subagents, one for each key moment. They also applied the fixes.
- **Changed after triage:** at the second key moment the coordinating agent removed a note that a run would have left for whoever sweeps it, as too much for the MVP.
- **Not reviewed again:** the fixes for the last round of the first and third key moments, since two rounds is the most `REVIEW.md` allows. The second key moment had one round, and the third reviewed its result.

| Moment | Round | Finding | About | Verdict | Resolution |
| --- | --- | --- | --- | --- | --- |
| 1 | 1 | C1 | Layouts get different clean-exit assumptions | Valid | A new list, "What is the same in all three layouts", says nothing waits for the queues today and that draining is ticket 39 item 5, undecided. Each layout now points to it and says only where drained rows would go. |
| 1 | 1 | C2 | Layout 3 charged with conflict resolution it may not need | Valid | Layout 3 now separates its two choices. Declarations are forwarded under both, and conflicts between tasks are resolved only when tasks are folded into one run. |
| 1 | 1 | C3 | Control check waived by an invented exception | Valid | The assumption is removed. Linux 95th percentiles of times are marked "Not comparable" in one note and in the list of such cells, and no conclusion rests on them. |
| 1 | 1 | C4 | The mark does not reach totals that include a marked part | Valid | A note above each power-loss table marks its whole-process times, and DuckDB's read process times and read memory are marked in their cells. The list of such cells says the same. |
| 1 | 1 | C5 | DuckDB thread argument drops its limitation | Valid | Sections 5.4 and 6 now say the thread counts were measured on 18 CPUs, that a lower `async_threads` was not tried, and that a run with one would settle it. |
| 1 | 1 | C6 | DuckDB musl risks stated as a ban and a fixed slowdown | Valid | Section 5.4 now states the packaging need and quotes the slowdown with its limit, and section 6 no longer says "musl blockers". The out-of-memory build is tied to 18 compiler jobs, since four succeeded. |
| 1 | 1 | C7 | Feather recovery result reversed | Valid | Section 5.4 now says `FileReader` failed on all 20 killed stores on each platform. |
| 1 | 1 | C8 | Lost rows placed in the socket instead of the parent's write | Valid | Layout 3 now says the kill cut the parent's write to the file. It names loss from the socket buffer separately, as not tested. |
| 1 | 1 | B1 | A long task in Layout 2 can lose rows at the size limit | Valid | Section 5.2, the summary and "The case against it" now say that a long task can lose its oldest rows at the limit even when the collector is healthy. Section 6 says Measurement 3's level disk does not apply to a running task. |
| 1 | 1 | B2 | A lock for each location does not make sweeping safe | Valid | Section 5.2 now states three costs: two parents can sweep one store, a sweep can take a store whose task is still starting, and `flock` and `fcntl` fail in different ways. No lock is designed. |
| 1 | 1 | B3 | Layout 2 hides disk growth, lost stores and the old parent's store | Valid | Section 5.2 now states each case: total disk without a limit, a parent that exits without sweeping, a disk that dies with the parent, and the dead parent's own rows. The shared list says rows can be pushed twice, which `AtLeastOnce` allows if run and position are kept. |
| 1 | 1 | B4 | Plain file's disk figure has a different basis | Valid | The cell is now 16.82 MiB, with 19.34 MiB given below the table as the most after any commit. The last-sample row no longer says "before close", and Arrow's cell says "after close". |
| 1 | 1 | B5 | Crate counts, draining and DuckDB's syncs treated unequally | Valid | Crates used on the target and crates in the lockfile now have separate rows, with "Not reported" where a research file gives no count. All layouts share one exit rule with draining undecided, and section 3 says DuckDB syncs every commit while the others sync none. |
| 1 | 1 | B6 | Unmarked totals and a waived control failure | Valid | Each of those totals now carries the mark or a note, and section 6 says the open times are not comparable and gives the WAL limit. Linux 95th percentiles of times are marked "Not comparable", and the invented assumption is gone. |
| 1 | 1 | B7 | Reversed, misattributed and overstated claims | Valid | Each statement is corrected to match its source, and `SIGTERM` now cites ticket 39 item 5 and says queued rows are lost uncounted. Section 5.4 adds what SQLite's upserts and `DELETE` need, and section 6 drops the build percentages. |
| 1 | 1 | B8 | Smaller lifecycle and sync omissions | Valid | Layout 1 now states the stranding. Layout 2 says an unreadable store's rows are lost uncounted and that `last_position` must come from the task's store, and section 1 lists both `fsync` calls. |
| 1 | 2 | C1 | Filesystem advice rules out engines too broadly | Valid | Section 6 now gives each engine's stated limit. It says plain file or Arrow might do only if that filesystem's locking, visibility and syncing suit them. |
| 1 | 2 | C2 | No shared directory does not force Layout 3 | Valid | Section 6 now says Layout 1 or Layout 3 remains, and that only a need to recover a finished task's unpushed rows forces Layout 3. |
| 1 | 2 | C3 | Plain file is not best with eight tasks on both platforms | Valid | Section 5.5 now claims only the shortest eight-task time on macOS, and says Arrow's was shortest on Linux. |
| 1 | 2 | B1 | Layout 4 does not say when a claim may be released | Valid | Section 5.4 now says the claim must last until the data writer and the push loop have stopped using the store, and gives the cost of releasing it too early or too late. It also states the cost of reading while writing. |
| 1 | 2 | B2 | Deleting a swept store can race, and a parent's clean exit is missing | Valid | Section 5.4 now says the claim must last until the whole store is deleted, that no new lock file may be made meanwhile, and that a deletion cut short must be recognisable. It also covers rows left when a parent exits cleanly. |
| 1 | 2 | B3 | Stored positions and the count of rows removed from dead runs | Valid | Section 5.2 now covers `last_position` at a clean exit and after the data writer dies, and says removed rows have nowhere to be counted yet. Section 5.4 says a clean exit can cause repeats if the confirmed position was not stored. |
| 1 | 2 | B4 | The types claim contradicts the check of negative zero | Valid | The "fit directly" claim is removed, and section 5.5 says how those types would be stored. Section 6 says the check was a small one of behaviour by the author, not a timing, not on the bundled version and not run for the other engines. |
| 1 | 2 | B5 | The case against the recommendation is incomplete | Valid | "The case against it" now gives all four engines' eight-task times, the space that is not given back, the risk in a power cut and the cost of avoiding it, and says Layout 4 was never measured. Arrow without zstd is named beside plain JSON Lines as adding no C. |
| 1 | 2 | B6 | Thread counts and the DuckDB conflict are misstated | Valid | The text now says SQLite, plain file and Arrow add no thread of their own. It says no conflict was seen, and that the 110 threads and the memory are totals for both copies together. |
| 1 | 2 | B7 | Section 5 was not fully updated for Layout 4 | Valid | The heading now says "every layout", and the shared point excepts a dead task in Layout 1. The engine notes name Layout 4 where a claim lock is needed, and say DuckDB's lock is no obstacle there. |
| 1 | 2 | B8 | Small differences from research 34 to 36 | Valid | The five statements and labels in sections 1 and 2 now match their research files. |
| 2 | 1 | C1 | A late shutdown batch can be counted lost twice | Valid | A stuck write that finishes late changes none of the run's counters or log totals. Before a living process lets a claim go, a note in the location says which rows were already counted, so a sweeping run does not count them again. |
| 2 | 1 | C2 | Growth when deletes keep failing is not explained | Valid in part | Growth past the limits while deletes keep failing is stated as accepted, and marked Derived. A file that cannot be deleted is passed over for the next oldest, and rows are counted as lost only when their file has gone. |
| 2 | 1 | C3 | No path from an abandoned open file to a push, and claims are tied to run status | Valid | The open file is closed when establish ends or the data writer dies, and a sweeping run recovers one that was never closed. A claim is now separate from a run's status, and can cover a swept location. |
| 2 | 1 | C4 | Higher position is not limited to one run, and the quotation is missing | Valid | "Higher position" now compares within one run only, and the maintainer's answer is quoted from `CONTEXT.md`. The elements that must apply within one file are named, and `has_newer_value` goes. |
| 2 | 1 | C5 | Recovery losses do not fit table counters, and the unit of deletion is unclear | Valid | Swept losses and unreadable databases get run-wide counters and their own warnings, which name the source run. Damage is handled file by file, and readable files beside a damaged one are still pushed. |
| 2 | 1 | C6 | Configurable disk limits have no answer and no marker | Valid | Both disk limits are now Derived as configurable, beside the queue limit and above zero. Each sweeping run applies the total it was given. |
| 2 | 1 | B1 | Several files break the one confirmed position | Valid | The data writer takes rows oldest first, so each file holds higher positions than the one before. Files are pushed and confirmed oldest first, and a confirmation above what was pushed is refused, though ticket 40 may change how confirmation works. |
| 2 | 1 | B2 | A stuck write at shutdown can double count and release the claim early | Valid | The claim outlasts the run until the work in progress stops or the process ends. A row counted at shutdown keeps that status, with a flag if it reached the disk, and nothing that finishes late changes the run's counters or log totals. |
| 2 | 1 | B3 | Swept losses do not fit the sweeping run's table counters | Valid | Swept losses go in a run-wide counter of the sweeping run, and the log record names the source run and the tables. A row lost after it was stored still counts in its table's `stored`, and a swept file that cannot be read counts as an unreadable database. |
| 2 | 1 | B4 | Question 8 is half-settled: where and how limits are set | Valid | All three limits are set beside the queue limit and must be above zero, marked Derived. Neither disk limit has to be larger than the other, and a run that does not sweep ignores the root's. |
| 2 | 1 | B5 | Keyed replacement within a file contradicts existing rules | Valid | The section now says that these apply within one file, and that `has_newer_value` goes, so a confirmed file can always be deleted. |
| 2 | 1 | B6 | An open file can be left unpushed after an exit, a kill or a writer's death | Valid | The open file is closed when establish ends or the data writer dies, and pushing goes on after a writer's death. A sweeping run treats a killed run's last file as closed, and rows that were never stored hold nothing back. |
| 2 | 1 | B7 | A sweeping run's end can pass its limit or drop a claim early | Valid | No new sweeping starts once the end begins, and the end returns at the limit, which also covers closing the file. A claim on a swept location is kept until the work there has stopped or the process has ended. |
| 2 | 1 | B8 | Disk and folders can grow without limit in four cases | Valid in part | A location with no database file left is removed, and deleting repeats until the run is under its limit. Counting live runs' bytes is marked Derived, with its cost to leftovers, and growth while deletes keep failing is stated as accepted. |
| 2 | 1 | B9 | Damaged-file rules are unclear for several files, live runs and the log | Valid | Damage is handled file by file, with one warning for each file. A live run also counts the unconfirmed rows of its own unreadable file as lost for their tables, because it knows which rows it stored there. |
| 2 | 1 | B10 | The start-up claim rule strands a folder whose maker was killed | Valid | A sweeping run may claim and remove an empty folder that nobody holds. An establish that loses its new folder this way starts again with a new run id, and does not fail. |
| 2 | 1 | B11 | The answer on keyed state across processes is missing | Valid | The answer is quoted word for word from `CONTEXT.md`, under the statement that the client promises no order between processes. |
| 2 | 1 | B12 | No rule for confirmed rows in a file deleted at a limit | Valid | Confirmed rows in such a file are purged, not lost. A confirmation that arrives after the file has gone changes no counter. |
| 3 | 1 | C1 | Writer death does not close the open file | Valid | The rules for closing a file and for the data writer's death now read the open file before they change anything, so a dead data writer's file is closed and its rows can be pushed. |
| 3 | 1 | C2 | No elapsed time triggers the shutdown limit | Valid | The limit now fires by itself when the elapsed time since the end began reaches it, and the optional action is gone. |
| 3 | 1 | C3 | A stuck push blocks every delete at a disk limit | Valid | A file being pushed is passed over at both disk limits, so the next oldest goes. Ticket 40 is left to say how long a push may take and how many may run at once. |
| 3 | 1 | C4 | Size checks and sweeps are never required | Valid | The guarantees now say that a run must check its size after each stored batch and delete until it is at or under its limit, and that a sweeping run must sweep at start and regularly. |
| 3 | 1 | C5 | Failed-delete logging contradicts the answer | Valid | Each run logs one warning at its first failed delete and the total when it ends. |
| 3 | 1 | C6 | The push-order promise contradicts retries | Valid | `NoLowerPositionLater` again covers only rows stored later, as before this ticket, and says that a repeated push may offer lower positions. |
| 3 | 1 | B1 | Failed-delete logging contradicts the answer | Valid | Each run logs one warning at its first failed delete and the total when it ends. |
| 3 | 1 | B2 | Rows are counted as purged while their file is still on disk | Valid | Deleting a file is now one step that succeeds or fails, and rows are purged only when it succeeds. The counting in the middle of a delete is gone. |
| 3 | 1 | B3 | A push in progress on the oldest file blocks deletes across the root | Valid | A file being pushed is passed over at both disk limits, so the next oldest goes. |
| 3 | 1 | B4 | Work can start after the shutdown limit | Valid | Every rule that takes or stores a batch, or starts a push or a delete, now needs the run to be inside its limit, measured by elapsed time. Closing the open file after a stuck write is still allowed. |
| 3 | 1 | B5 | Counters can rise after a run has ended | Valid | No delete is made and no confirmation is taken once a run has ended, so none of its counters changes after that. |
| 3 | 1 | B6 | Two-step deletes and dead logic can go | Valid | Deleting and closing a file are each one step, and redundant fields are worked out from others. A run counts an unreadable file and its unconfirmed rows when it finds the file, which makes the extra field unnecessary. |
| 3 | 1 | B7 | Open question 25 is out of date | Valid | The text of open question 25 now matches the rules, and it stays open. |
| 3 | 1 | B8 | Missing Derived markers, and a size check only in prose | Valid | The closing of the open file at the end, and the use of elapsed time, are now marked Derived in both places, and the size check after each stored batch is now something a run must do. |
| 3 | 2 | C1 | Unreadable-file warnings do not name the file | Valid | The warning for an unreadable file now shows the file's sequence beside its run id. |
| 3 | 2 | C2 | The glossary still promises one latest value per key | Valid | The glossary and the comment on table kinds now say that a keyed state table holds the latest value per key within each file, and that the receiver keeps the latest across a run's files. |
| 3 | 2 | B1 | A failed delete can mark a file that was not next | Valid | One shared condition, `is_next_at_limit`, now says which file goes next at a disk limit, and both limit deletes and `FailDeleteFile` use it. |
| 3 | 2 | B2 | A run can end before its last loss is counted | Valid | A comment on `FinishClosing` says that a run ends only after every loss already reported to the log rules has been counted. |
| 3 | 2 | B3 | The open file is not closed when the closed ones cannot be deleted | Valid | A run over its limit now closes its open file first if it has no closed file it can delete. |
| 3 | 2 | B4 | Two comments are out of date | Valid | The comment on deleting a file now counts three rules, and the one on `is_working` lists the work that needs it. |

### Gates

- Baseline: `just check` on the untouched worktree at `28538e7` ended "All checks passed and the worktree is unchanged."
- With every change in place and before the commit, `just check` ended "All checks passed and the worktree is unchanged."
