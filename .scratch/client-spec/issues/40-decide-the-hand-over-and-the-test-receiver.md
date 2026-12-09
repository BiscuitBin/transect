# 40: Decide the hand-over and the test receiver

**Status:** handed back on 2026-12-09 (UTC): the maintainer's answers recorded and carried into the specification, reviewed in two rounds at each of two key moments, no code; not pushed

**Blocked by:** ticket 39, which decides which process pushes and what a run's database is, and through it ticket 38, which decides what a row holds.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort. It needs `AskUserQuestion`.

**What to build:** The maintainer decides what the client sends, how it sends it, what confirms it, and what the minimal test receiver must do to show that the MVP works. The specification carries the client's side as rules.

**Questions it owns:**

- Open question 15: the form of the hand-over.
- Open question 20: the rest of what makes a declaration valid. The names the client's own fields take follow the hand-over, and case may follow the engine.
- Open question 25: whether a hand-over carries the stored position.
- With no number today: when a push happens and what runs it; retries; how a failed push is reported; and what the test receiver must do.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets", "Worked hand-over examples" and "What is transmitted".
- The hand-backs of tickets 38 and 39.
- `research/12-hand-over-confirmation-and-purge.md`, "Verdicts" and "What the findings bear on"; `research/21-what-makes-a-declaration-valid.md`; `research/29-columnar-compression-of-time-series-tables.md`, "Bearing on open question 15"; `research/31-how-an-application-and-its-components-identify-themselves.md`, "`surface HandOver`"; and `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`, section 8.2.
- Decision 0005, which bans `openssl-sys`, and `docs/project/purpose-and-scope.md`, which says this repository provides no server.

**What to put to the maintainer, in this order:**

1. **Format and protocol.** Compare at least a plain text format, a columnar format and the stored files themselves, over HTTP unless there is a reason not to. Prefer what keeps the test receiver small and a later real collector possible. Say what each adds as a dependency. Say whether the MVP needs authentication or TLS, or only talks to a receiver on the same machine. Say how the host names the receiver, and what establish does when it names none or the receiver cannot be reached.
2. **Confirmation.** What the receiver answers, and what it must have done first. Whether the hand-over carries the stored position. What the client does with a partial confirmation, one above the stored position, and one for a run it does not know. What a hand-over carries as `last_position` for a run whose process was killed, when the process that pushes it never knew the highest position assigned.
3. **When and how it pushes.** What starts a push, how large one may be, and whether a push happens at the end of establish, within ticket 39's limit. Which thread runs it, so that a slow receiver never stops rows being stored and never blocks a write.
4. **Failures.** The time limit on one attempt, how retries are spaced, and what happens when the receiver refuses the same data every time. How the host learns that pushes are failing: today no counter and no log record covers it.
5. **Repeats.** A lost confirmation means the same rows are sent again. What the receiver uses to recognise them.
6. **Names.** What is left of open question 20: the length limit and its unit, whether case is folded, the rest of the grammar, the reserved words, and the names of the client's own fields.
7. **The test receiver.** Where it lives, such as a test fixture that is never published. How it can be told to be down, slow, to refuse, and to lose a confirmation. What it records, so that a test can compare every row written with the rows confirmed and the losses counted. What exact check shows that the MVP is done.

A hand-over names its run and nothing else about its producer. Put as one choice whether that is enough for the MVP, with the task's id as an ordinary column. If it is not, that is a new gap: it becomes an open question with a ticket that owns it, as `CONTEXT.md` says, and planning stays blocked until then.

**What the specification must hold afterwards:** rules for starting a push, its success and its failure; what a failed push counts and logs; and every refusal open question 20 settles. The format, the protocol and what the receiver must do are recorded in this ticket's hand-back for ticket 42.

**Out of scope:** a real collector, object storage and compaction; compression beyond what the chosen format does by default; a producer identity scheme; building the receiver.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the answers are recorded and before the specification changes, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. Trace a receiver that is down and returns, one that stores rows and then loses the confirmation, and one that always refuses. Is any row purged before it is confirmed, or not recognisable as a repeat?
2. Can a slow or dead receiver block a write, stop storing, or hold up the end of establish past its limit?
3. Could someone build the client and the receiver apart, from the text alone, and have them work together?
4. Could the MVP's done check pass while rows are missing?
5. Does every change match a recorded answer, and is anything filled in marked "Derived"?

**Acceptance criteria:**

- [x] Every owned question is answered by the maintainer, verbatim in the hand-back
- [x] The hand-back gives one worked example of a push, its confirmation, and a repeat after a lost confirmation
- [x] The hand-back states what the test receiver must do, and the exact check that shows the MVP is done
- [x] The rules model pushes, failed pushes, what a failed push counts and logs, and every refusal of a declaration, and the invariants and surfaces agree with them
- [x] The glossary, the count of open questions and every comment that cites a removed question are updated
- [x] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [x] Neon and Astra both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] No code and no dependency is added

## Hand-back

### The questions and the maintainer's answers, verbatim

All were answered on 2026-12-08, local time; the headings give UTC. "(Recommended)" is part of the label the maintainer was shown. "(notes only)" means no option was selected.

#### Dialog answered 2026-12-09 00:37 UTC

**Collector.** Where will the real collector run, compared with the container that holds your parent and tasks? The MVP only needs a small test receiver, but this decides whether the push format and protocol must allow for a network, encryption and sign-in later.

- Answer: "Same cluster or network"
- The option's description: A service the pods reach over a private network. Encryption and sign-in may come later.

**Delay.** How soon after a row is written should it normally reach the receiver? Your disk goes when the parent does, so this is also roughly how much recent data a crash can lose. Pushing more often means more, smaller database files and more work in each task.

- Answer: "It should be configurable, but I would say every five to ten minutes typically.  Some loss is acceptable under normal operating conditions. There shouldn't be (much) loss.  We should consider having a final push on shutdown if possible ( or at least making it possible for the user to set up the ability to have a final push).  For the most part, we should only see loss upon failure. And in those cases, logs and prometheus metrics are more appropriate."


#### Dialog answered 2026-12-09 02:23 UTC

**Push format.** What should Transect send to the receiver: the closed DuckDB file as it is, or its rows converted to another format? Every push will say which format it uses, so another can be added later. Sizes are for 100,000 of our test rows.

- Answer: "Whole DuckDB file (Recommended)"
- The option's description: The least work inside your tasks and the smallest push, and it needs no conversion code. Costs: the collector must use a DuckDB at least as new as the file's format, so it is upgraded first, and the layout inside the file becomes a contract we must document. Your app's duckdb 1.2.2 could not read these files by default.
- Its preview:

  ```text
  POST the closed .duckdb file over HTTP

  Size:       about 6 MiB
  Host work:  stream a file from disk
  Client adds: an HTTP client only
  Collector:  needs DuckDB 2.0 or later
  Tiny push:  0.5 MiB even for 1 row
  Test needs: duckdb Python package

  The layout inside the file is now public:
  tables, columns, Transect's own fields
  ```

**Receiver.** How does your application tell Transect where the receiver is, and should start-up fail if the receiver is down? For the MVP this is plain HTTP on your private network, with no encryption or sign-in. An https address is refused until encryption is really supported.

- Answer: "Required, not contacted (Recommended)"
- Notes: "If the receiver is down it should keep trying with exponential backoff, with jitter (avoid thundering herd). Most of our pods are long running so as long as the reciever isn't down for too long the data should eventually be published."
- The option's description: A missing or malformed address fails loudly at start. A receiver that is down does not: rows wait on local disk, so your app never depends on the collector to start. A wrong but valid address shows up only as failed pushes.
- Its preview:

  ```text
  # names are placeholders
  Production(
      location="/var/transect",
      endpoint="http://collector:8080",
  )

  no endpoint        -> error at start
  bad or https URL   -> error at start
  receiver is down   -> starts, keeps rows
  Fake(endpoint=...) -> error
  ```

**Confirm.** What does the receiver confirm: a whole file, or rows up to a position? You earlier approved sending a run's last position with each push, and confirming by position. Files are now pushed and deleted whole, so confirming a file is simpler. If a confirmation is lost, the same file is sent again.

- Answer: "Whole file (Recommended)"
- The option's description: The receiver says yes only after safely storing the whole file. It recognises a repeat by run id and file number and says yes again. This removes several special cases, and killed tasks look like any other. Cost: the collector can't tell that rows were lost at the very end of a run; your logs and counters still show it.
- Its preview:

  ```text
  push     run R, file 1
  answer   200, confirmed, run R, file 1
           -> client deletes file 1

  confirmation lost:
  push     run R, file 1 again
  receiver already has it, stores nothing
  answer   200, confirmed, run R, file 1

  Gone: partial confirmation, last and
  stored position on the push
  Rows still carry run id and position
  ```

**Refused file.** What should happen when the receiver keeps refusing a file? A run's files go in order, so one bad file holds up the rest. But many errors have nothing to do with the file: a wrong URL gives 404, and a proxy's size limit gives 413.

- Answer: "Drop on a clear refusal (Recommended)"
- The option's description: A file is dropped only if the receiver itself answers that it will never accept that file. Its rows are counted as lost and logged, and the next file goes. Every other error is retried, so a misconfigured proxy or URL deletes nothing until the disk limit is reached.
- Its preview:

  ```text
  422 + refused, run R, file 1, reason
    -> delete file 1, count its rows lost,
       log a warning, push file 2

  anything else (404, 413, 500, timeout)
    -> keep the file, try again later

  disk limit reached
    -> oldest file goes, counted as lost
  ```


#### Dialog answered 2026-12-09 02:30 UTC

**Close file.** What should make Transect close the current database file and push it while a process is running? You said every five to ten minutes, configurable. With a timer alone, a task that writes about 1.7 million rows in five minutes would fill its 100 MiB limit with one file and lose all of it, even with a healthy receiver.

- Answer: "5 minutes or 25 MiB (Recommended)"
- The option's description: Whichever comes first, both configurable. A normal 100,000-row task stays in one file, and a very busy one sends several as it goes. A crash of the container can lose up to about five minutes of a live process's rows. Switching files should take about 15 to 25 ms on the background thread (estimated, not measured).
- Its preview:

  ```text
  Config(                    # placeholders
      push_interval=300,     # seconds
      max_file_size=25 MiB,  # file + log
  )

  100,000 rows, under 5 min: 1 file, 6 MiB
  2 million rows in 5 min:   about 7 files
  no new rows:               nothing sent

  Timer is spread at random, so pods that
  start together do not push together
  ```

**Sweep pace.** How often should the parent look for files left by finished or killed tasks? This can differ from the five-minute timer. If eight 10-second tasks keep running, each leaving about 6 MiB, five minutes of leftovers come to about 1,400 MiB. That is over the 1,000 MiB total limit, so rows would be lost with a healthy receiver.

- Answer: "Every 5 seconds (Recommended)"
- Notes: "make it configurable"
- The option's description: Configurable. Looking in a folder is cheap, the files are already finished, and the number of pushes stays the same. Finished tasks' rows leave the disk within seconds, so a crash risks little of them.
- Its preview:

  ```text
  parent's own rows:  every 5 min or 25 MiB
  finished tasks:     found within 5 s
  killed tasks:       found within 5 s

  receiver down: no extra attempts; the
  backoff applies to the whole process
  ```

**Final push.** Who should make a final push when their Transect block ends? You asked for one if possible. The parent matters most, because its disk goes with it. A task's leftovers are picked up by the parent within seconds, so a push there would mostly make the task exit later.

- Answer: "Parent yes, tasks optional (Recommended)"
- The option's description: A process that sweeps makes a final push by default, of its own files and finished tasks' files. Others don't unless you turn it on, so tasks exit quickly even when the receiver is down. Cost: a process with no sweeping parent must turn it on, or its last rows stay on disk.
- Its preview:

  ```text
  # parent: final push is on
  Production(..., sweep=True)
  Config(shutdown_timeout=20)   # optional
  # task: off, the parent picks it up
  Production(...)

  Parent's block ends:
   1. store queued rows, close the file
   2. push own and finished tasks' files
   3. stop at the limit: 2 s unless raised

  A healthy receiver should need about 1 s
  for 50 MiB (estimate). Kubernetes allows
  30 s by default. Wait for your tasks
  before the block ends.
  ```

**Push limits.** How long may one push take, how many may run at once, and how far apart should retries get? A file being sent can't be deleted at the disk limit, so these must be bounded. You asked for exponential backoff with jitter.

- Answer: "30 s, one, up to 60 s (Recommended)"
- Notes: "make it configurable"
- The option's description: Each process sends one file at a time and gives an attempt 30 seconds, configurable. Retries wait longer each time, up to a minute, at a random point so pods don't return together. It never gives up while the file is on disk.
- Its preview:

  ```text
  one push at a time in each process
  one attempt: 30 s in all, configurable

  after a failure, wait a random time up to
    1 s, 2 s, 4 s, ... 60 s
  after a success, start again at 1 s

  The wait is per process, not per file.
  A separate thread does it: writes and
  storing never wait for the receiver.
  ```


#### Dialog answered 2026-12-09 02:35 UTC

**Push errors.** How should your application find out that pushes are failing? Today nothing counts or logs it. You mentioned logs and Prometheus metrics. Transect already has two ways to report on itself: a diagnostics snapshot your code can read, and warnings in your app's own logs.

- Answer: "Snapshot and logs (Recommended)"
- The option's description: Failed pushes are logged and also appear in the snapshot, which your code can copy into your own Prometheus metrics in a few lines. No new dependency.
- Its preview:

  ```text
  log, WARNING:
    first failed push, then the total when
    the run ends
    each file the receiver refuses: run,
    file, reason, rows lost

  snapshot (names are placeholders):
    push_failures   failed attempts so far
    last_push_at    last confirmed push
    push_status     ok | failing
  ```

**Row size.** How should a row's size be measured, and what should the default maximum be? A row over it is refused and counted. You chose encoded size earlier, but a DuckDB file is only compressed later, so a single row has no exact size in it. Adding up the bytes of its values is close and cheap. The maximum also bounds memory, as up to 10,000 rows can wait in the queue.

- Answer: "Value bytes, 256 KiB"
- Notes: "Same as gcp cloud logging max log event size. Which is a familiar base line for the initial users."
- The option's description: Measured the same way. Takes large JSON without any setting, but a burst of huge rows could use about 2.5 GiB of memory.
- "The same way" refers to the first option, "Value bytes, 64 KiB (Recommended)", which was shown beside it. Its preview:

  ```text
  bool 1, integer/float/timestamp 8
  text and tenant values: UTF-8 bytes
  bytes: their length
  json: its compact text, in UTF-8 bytes
  missing optional value: 0
  Transect's own fields: not counted

  max_row_size = 65,536 bytes
  ```

**Name rules.** Which names may namespaces, tables, columns and tenant levels have? You settled on ASCII letters, digits and underscores, with a length limit. DuckDB treats userId and userid as the same name, even in quotes, so upper case needs a rule.

- Answer: "Lower case, 63 (Recommended)"
- The option's description: One simple rule with no surprises about case, and it fits Python's usual style. It narrows your earlier answer, since upper case is refused. It can be relaxed later without breaking existing tables.
- Its preview:

  ```text
  starts with a-z, then a-z, 0-9 or _
  1 to 63 characters

  accepted: ops, request_log, org_2
  refused:  userId, 2fast, _id, empty

  Refused loudly when the table is declared
  ```

**Field names.** What should Transect's own columns be called inside the files it pushes, and which words should be reserved? They sit beside your columns, so the names must never clash. You settled earlier that some words are reserved.

- Answer: "_transect_ prefix, short list (Recommended)"
- The option's description: Your names can't start with an underscore, so they can never clash, and Transect can add fields later. Only names that DuckDB or Transect uses itself are reserved, so columns such as order, name and position stay free.
- Its preview:

  ```text
  _transect_position
  _transect_observed_time
  _transect_attribution
  _transect_tenant

  reserved as a namespace:
    transect, main, temp, system,
    information_schema, pg_catalog
  reserved as a column or tenant level:
    rowid
  ```


#### Dialog answered 2026-12-09 02:49 UTC

**Test server.** Where should the small test receiver live, and how do tests make it misbehave? This repository ships no server, so it is only ever test code and is never published.

- Answer: "Python test helper (Recommended)"
- The option's description: A small HTTP server inside the Python tests, which opens each pushed file with the duckdb package. Tests control it directly from Python. It is the smallest choice.
- Its preview:

  ```text
  # names are placeholders
  with TestReceiver() as rx:
      rx.down() / rx.slow(5) / rx.refuse()
      rx.lose_next_confirmation()
      run_parent_and_tasks(endpoint=rx.url)
      rx.rows(run_id, "ops.request_log")

  Records: every push and repeat, table
  definitions, tenant levels, rows, and the
  latest value for each key
  ```

**Done check.** What exact check shows that the MVP is done? It must fail if a single row goes missing uncounted. Each task therefore saves its counters just before it exits, and the test compares rows written with rows received plus losses counted, run by run.

- Answer: "Small in CI, full at sign-off (Recommended)"
- The option's description: Every case runs in CI with fewer rows and smaller limits, so it stays fast. The MVP is done only when the full-size run passes too. Risk: a problem that shows only at full size is found at sign-off.
- Its preview:

  ```text
  1. No loss: parent + 8 tasks, 100,000 rows
     each, paced: every row arrives
  2. Burst: 100,000 rows at full speed:
     written = received + counted lost
  3. Killed task: every row it had stored
     arrives
  4. Receiver down then back, slow,
     refusing, losing a confirmation
  5. Both disk limits: every missing row is
     counted

  CI: 8 x 5,000. Sign-off: 8 x 100,000
  ```

**Producer id.** Is it enough for the MVP that a push names only its run, and nothing about which application or task produced it? A run id is a random-looking id made at each start.

- Answer: "Design it now"
- The option's description: Becomes a new open question with its own ticket. Planning the MVP stays blocked until it is answered.


#### Dialog answered 2026-12-09 03:02 UTC

**Queue memory.** Should the in-memory queue also have a limit in bytes? With rows of up to 256 KiB, a burst of very large rows could fill the 10,000-row queue with about 2.5 GiB and get the container killed for using too much memory. A second limit stops that without refusing large rows in normal use.

- Answer: "(notes only)"
- Notes: "given the stats that we have on DuckDB's write throughput, give me an idea of what the likely maximum throughput is for the maximum rows row size, as well as what an estimated mean and median cases would be.  Just estimate the space for the day that we have now. If we think it'd be worth it, we can create a ticket later on to do a more thorough estimate, potentially after the MVP has been put together."

**Producer.** You want producer identity designed before the MVP. What should a push be able to say about who produced it? This sets the scope of the new ticket; the exact fields get decided there. Choose all that you need.

- Answer: "Application or service, Library or component, Process or task, Pod or machine, \"As part of the mvp, the run id should be available to the client so that they can add it to their log events, so that logs and data from Transect can be correlated. Later after the mvp we should look at integrating with otel so that we can capture trace/span id's.\""

**When.** When should the producer identity ticket be worked? It adds to the push, so the final check of the specification (ticket 41) has to come after it.

- Answer: "Right after ticket 40 (Recommended)"
- The option's description: I write it up as ticket 43 and make ticket 41 wait for it. Ticket 40 finishes now with the run id only, and the push leaves room for more fields. The research is already done, in ticket 31.
- Its preview:

  ```text
  40 hand-over  ->  43 producer identity
                ->  41 final check
                ->  42 decision record
  ```


#### Dialog answered 2026-12-09 03:04 UTC

**Queue memory.** With those estimates, should the in-memory queue also have a limit in bytes? DuckDB stores roughly 67 to 112 MiB a second in one process. A queue of 10,000 maximum-size rows (about 2.5 GiB) would take 22 to 37 seconds to store, far past the 2 seconds allowed at exit. Ordinary rows never get near any of these limits.

- Answer: "Add a 64 MiB limit (Recommended)"
- The option's description: About as much as DuckDB can store in one second, so a full queue should still fit in the 2 seconds at exit. The queue is full at 10,000 rows or 64 MiB, whichever comes first. Configurable.
- Its preview:

  ```text
  row size   queue full at     time to store
  200 B      10,000 (2 MiB)    about 0.02 s
  1 KiB      10,000 (10 MiB)   about 0.1 s
  256 KiB    256 (64 MiB)      0.6 to 1 s

  8 tasks at once: up to 512 MiB in all,
  about 1.7 s each to store
  ```

#### Dialog answered 2026-12-09 05:12 UTC

**Lost rows.** Should the MVP's done check be able to name each lost row? Today it compares rows missing at the receiver with the number counted as lost, table by table. Two bugs in one table could cancel out: a row counted as lost that still arrives, and another lost without being counted. The check would pass. Both bugs at once are unlikely, and each is tested separately elsewhere.

- Answer: "Totals are enough (Recommended)"
- Notes: "Be do allow of the the thing to be configured with a test component that can capture all submitted rows (pre-filters, etc.)."
- The option's description: Keep the check as it is. The hand-back states the limit plainly. No extra mechanism in the client, and nothing a production host could come to rely on.
- Its preview:

  ```text
  missing rows at receiver = counted losses,
  for each table of each run

  Known limit: one wrongly counted row that
  arrives can hide one uncounted loss in the
  same table. The case that cuts the end
  short checks a bound, not which rows.
  ```


#### Dialog answered 2026-12-09 05:13 UTC

**Test capture.** Your note said to allow Transect to be configured with a test component that captures all submitted rows, before any filtering. Today the fake reporter used in tests already records every write and what happened to it, but it replaces production entirely: nothing is stored or pushed. Which did you mean?

- Answer: "Fake reporter is enough"
- The option's description: Tests that want every submitted row use the fake reporter. The production path stays as it is. Nothing new for the MVP.
- Its preview:

  ```text
  with confluence.establish(Fake()):
      ...
  records: every write, its values, its
  outcome (accepted, refused, ...)
  nothing stored, nothing pushed
  ```

The estimate given between the two "Queue memory" questions, at the maintainer's request. The byte rate, 67 to 112 MiB a second, comes from research 34 (Linux, 100,000 rows, 1,000 or 10,000 to a commit, 188 bytes of log a row), and the last column for eight tasks from its measurement 2. The rows at 1 KiB and 256 KiB assume the same bytes a second, which was not measured; the 1 KiB mean is an assumption.

| Row size | One process, rows a second | Each of 8 tasks, rows a second | Time to store a full 10,000-row queue |
| --- | --- | --- | --- |
| About 200 bytes (the test rows' median is about 160) | 370,000 to 620,000 | about 210,000 | about 0.02 s |
| 1 KiB | 70,000 to 115,000 | about 38,000 | about 0.1 s |
| 256 KiB | 270 to 450 | about 150 | 22 to 37 s |

### What the answers settle, and the change to make from them

This was written before the specification changed, and corrected since wherever the review of the rules changed them. "Derived" marks what no answer covers. Names of settings and of snapshot fields are placeholders. Every name in the request, the answers and the file is exact.

**The later answer wins.** "Queue memory" was answered first with a request for an estimate, then with "Add a 64 MiB limit". "Whole file" replaces the confirmed hand-over's `last_position` and confirmation by position, and its option said so. "Value bytes, 256 KiB" replaces "Encoded size, later". "Lower case, 63" narrows ticket 26's "ASCII letters", and its option said so. "Delay" asked for five to ten minutes; "5 minutes or 25 MiB" sets the default.

**What is pushed (open question 15, removed).**

- A push sends one closed database file, as it is on disk, over plain HTTP. There is no encryption and no sign-in in the MVP.
- The request: `POST <endpoint>/v1/runs/<run id>/files/<file number>`, with the file as the body, its `Content-Length`, and `Content-Type: application/vnd.transect.duckdb; version=1`. Derived, except that each push says which format it uses. The run id is a lower-case UUID with hyphens. File numbers are decimal, start at 1 and can have gaps. A receiver that does not know the format answers 415, which is an ordinary failure.
- A closed file is never written again, so a repeat sends the same rows. Derived: a file is pushed only when DuckDB has left no log beside it. One that still has a log, after a kill, a stuck write or a failed close, is first recovered by opening and closing it under the claim. A file that opens and holds no rows, even one killed before its tables were made, is never pushed, only deleted.
- The layout inside the file is a contract, and `PrivateOnDiskForm` goes. Version 1, all Derived except the names of the `_transect_` fields:
  - `transect.file` has one row: `layout_version` (INTEGER, 1), `run_id` (VARCHAR) and `file_number` (BIGINT).
  - `transect.tables` has one row for each table with rows in the file: `namespace`, `name` and `definition`, all VARCHAR. `definition` is a JSON object with these keys, all always present:
    - `kind`: `"time_series"` or `"keyed_state"`.
    - `tenant_scope`: `"tenant_scoped"` or `"tenant_free"`.
    - `tenant_levels`: the level names in declared order; `[]` if tenant-free.
    - `columns`: a list of `{"name": <text>, "type": <type>, "required": <true or false>}`, where the type is `"boolean"`, `"integer"`, `"float"`, `"text"`, `"bytes"`, `"timestamp"` or `"json"`.
    - `key`: the key columns' names; `[]` for a time series table.
  - Each such table is a DuckDB table called `<namespace>.<name>`, with `_transect_position` (BIGINT), `_transect_observed_time` (TIMESTAMP), `_transect_attribution` (VARCHAR: `attributed`, `unattributed` or `untenanted`) and, only if it is tenant-scoped, `_transect_tenant` (a STRUCT with one VARCHAR field for each level, in declared order; NULL when unattributed), and the declared columns. Columns are read by name: their order means nothing, here or in `definition`.
  - Column types: boolean BOOLEAN, integer BIGINT, float DOUBLE, text VARCHAR, bytes BLOB, timestamp TIMESTAMP, json VARCHAR holding the JSON text. TIMESTAMP is DuckDB's type without a time zone, in microseconds, and holds the time in UTC. An absent value is NULL.
  - A keyed state table holds one row for each slot. Nothing else in the file is part of the contract. A receiver ignores whatever else it finds in the schema `transect`, and JSON keys it does not know, which leaves room for ticket 43.
- The file uses the storage format of the DuckDB bundled in the client. The collector needs a DuckDB that reads it, so the collector is upgraded first. Derived: a receiver that cannot read a file's storage format, or finds another run id or file number inside it than in the request, must not refuse the file. It answers 500, an ordinary error, so that nothing is deleted.

**The receiver's address.**

- A production establish names the receiver's `endpoint`. It is refused loudly if it is missing, malformed or not `http`. The fake reporter has no such parameter. Derived: a path in the address is kept, any `/` at its end is dropped, and `/v1/runs/...` is added; a user name, query or fragment is refused.
- Establish does not contact the receiver. If it is down, rows are stored and pushes are retried.

**Confirmation and repeats (open question 25, removed).**

- The receiver answers 200 with `{"confirmed": true, "run_id": "<run id>", "file": <number>}`, only after it has safely stored the whole file. Nothing else confirms. Derived: the JSON form of this answer and of a refusal. The client reads the status and at most 64 KiB of body, and ignores the answer's content type and any other key. A 200 with another body, or for another run or file, is an ordinary failure; redirects are not followed.
- The receiver recognises a repeat by run id and file number, stores nothing, and confirms again. Derived: it does not compare the bytes, so a repeat whose bytes differ is confirmed too.
- A hand-over carries no `last_position` and no stored position. Partial confirmation, a confirmation above what was pushed, one for an unknown run, and the last position of a killed run no longer arise. The snapshot still shows the last and stored positions. Derived: it also shows `confirmed_position`, the highest position in any of the run's own confirmed files.
- The collector cannot see rows lost after a run's last stored row. Rows still carry their position, and the receiver still keeps the higher position for a keyed value, within one run.

**A refused file.**

- Only this is a refusal: 422 with `{"refused": true, "run_id": "<run id>", "file": <number>, "reason": "<text>"}`, for the file just sent. Its rows are counted as lost and logged, the file is deleted, and the run's next file goes.
- Derived: the rows are counted, and the warning logged, when the run that got the refusal deletes the file: in `lost_after_store` for the run's own tables or in `swept_rows_lost` for a swept run. A sweeping run opens each leftover file before it pushes it, and counts its rows then, so a refusal needs no second look. A file it cannot open is an unreadable database, as ticket 39 settled, and is never pushed. If the delete then fails, it is tried again later, and the file is not pushed again by that run. A file that survives, because its delete failed or its run ended first, still holds its rows and has not been counted, so a later run that finds it may push it again, and only the run that deletes it counts it.
- Derived: a confirmed or refused file is finished for the run that got the answer. At a disk limit finished files are deleted first, and never counted as a loss again.
- Every other outcome is an ordinary failure: the file is kept and tried again. At a disk limit the oldest unfinished file goes, as ticket 39 settled.
- Derived: a refusal shows that the receiver is working, so it ends the waiting as a confirmation does, and is not counted in `push_failures`.

**When a file is closed.**

- During a run, the open file is closed after 5 minutes, or when the file and its log reach 25 MiB, whichever comes first. Both are configurable. Derived: the 5 minutes start when the file's first row is stored; the time is spread at random by up to 20% either way for each file, and the size is checked after each stored batch. An open file with no rows is left open.
- Derived: a batch holds at most 8 MiB of value bytes, or the file size limit if that is smaller, or one row if that is larger, so that one batch cannot carry a file far past its limit.

**Who pushes, and when.**

- A thread of its own sends files, so a slow or dead receiver never blocks a write or stops storing. Derived: only a final push makes anything else wait for that thread. The data writer keeps the run's own disk limit after each stored batch, as ticket 39 says. In a sweeping run, one more thread looks for leftovers, opens them and keeps the root's limit. So both limits and the 5-second look go on while a push is in progress.
- One push at a time in each process. Derived: that number is not configurable, and "make it configurable" is read as the times: 30 seconds for one whole attempt, 1 second for the first wait and 60 seconds for the longest. If a process has two production runs, on two confluences, they share the one push and the one wait; after a failure the limit doubles from where it is, but is kept within the failing confluence's first and longest waits. A push left behind by a run that has ended counts until it stops.
- After an ordinary failure the thread waits a random time between zero and a limit, which starts at 1 second and doubles to 60. A confirmation sets it back to 1. The wait is for the whole process, not for a file, and it never gives up. Derived: the longest wait may not be below the first.
- Derived: each run's files go oldest first, and the next waits until the one before is confirmed, refused, deleted or found unreadable. Runs with a file to push wait in one line in each process. After one attempt, whatever its outcome, a run that still has a file goes to the back. A run takes its place in the line when its claim is made and keeps it while it has nothing to push, so a run that has been idle goes ahead, once, of runs that made attempts since. So no run is shut out, and one file that always fails holds up another run's file by at most one attempt and two waits: 150 seconds by default. Several such files take longer.
- A sweeping run looks for leftovers at start and every 5 seconds, configurable.
- Derived: every new time and size setting must be above zero, or it is refused loudly.

**The final push.**

- A sweeping run makes one by default, and any other run only if it is turned on. Derived: the setting is `final_push`; unset, it follows `sweep`, and it can also be turned off for a sweeping run.
- It comes after the queued rows are stored and the open file is closed, and inside the shutdown limit: 2 seconds by default. It covers the run's own files and, in a sweeping run, leftovers. Derived: a sweeping run with a final push looks for leftovers once more, when its end begins, and pushes what it finds. This replaces ticket 39's Derived "starts no new sweeping once its end begins", which still holds for a sweeping run whose final push is turned off.
- Derived: once the run has stored its queue and closed its open file, it ends a wait in progress and tries at once, so no other run's push slips in while it drains. Failures are retried, with the same waits, until nothing is left to push or the limit is reached. A push still running at the limit is left behind, and its claim is kept, as ticket 39 settled.
- Derived: a run without a final push starts no push once its end begins, and does not wait for one in progress. For such a run this replaces ticket 39's Derived rule that a clean end waits for a push in progress.
- Derived: a run with a final push also waits for its last look, inside the limit. Without one, it waits for no leftover being opened or recovered. Any run waits, inside the limit, for a delete in progress, so that its loss is counted.
- Derived: work left behind, whether a push or the opening or recovery of a leftover, deletes nothing and changes no counter or log total once the run has ended. Its claim is kept until it stops. The answer to a push left behind still ends or starts the wait, which belongs to the process. Whoever sweeps the location next pushes the file again, and the receiver recognises a repeat.
- The documentation tells the host to wait for its tasks before the parent's block ends, and to raise the limit in the parent if it needs to, below Kubernetes' grace period.

**How the host learns of failures.**

- The snapshot gets `push_failures` (failed attempts), `last_push_at` (the last confirmed push) and `push_status` (`ok` or `failing`). Derived: they cover a run's own files and swept ones, and the status is `failing` from an ordinary failure until the next confirmation or refusal.
- Failed pushes are logged at WARNING: the first at once, then the total when the run ends. Each refused file gets one WARNING with its run, file number, reason and rows lost. Derived: a logged reason is cut at 200 characters.
- `TwoChannels` stands: Transect exposes no Prometheus metrics of its own, and a host can copy the snapshot into its own.
- The run id is readable by the host while the run is in force, so that it can be added to the host's log events. The snapshot already exposes it. Ticket 43 may make it easier to reach.

**Row size and the queue (open questions 21 and 16, removed).**

- A row's size is the sum of its values' bytes, as the preview under "Row size" lists them: boolean 1; integer, float and timestamp 8; text and tenant values their UTF-8 length; bytes their length; json the UTF-8 length of its compact text; an absent value 0. Transect's own fields are not counted. Derived: only the tenant values the row stores count, as ticket 38 says; compact means no spaces between tokens and non-ASCII characters written as themselves, and the same text is stored.
- The default maximum is 256 KiB (262,144 bytes), configurable.
- The queue is full at 10,000 rows or 64 MiB of value bytes, whichever comes first. Both are configurable. Derived: the byte limit counts the same rows as the row limit, and a byte limit below twice the maximum row size is refused loudly, so that the rule below always ends.
- Derived, extending ticket 38's rule to bytes. When a row would pass one limit or both:
  1. Refuse it as `rejected_queue_full`, and evict nothing, if its table already holds most, or is tied for it, in the unit of any limit the row would pass. The new row does not count.
  2. Otherwise evict the oldest queued row of the other table that holds most, again and again, until the new row fits: in bytes if the byte limit would be passed, and otherwise in rows.

  In rows alone this is ticket 38's rule unchanged. One large row can evict many small ones, each counted in `lost_evicted`.

**Names (open question 20, removed).**

- One rule for namespaces, tables, columns and tenant levels: `[a-z][a-z0-9_]*`, 1 to 63 characters.
- Reserved as a namespace: `transect`, `main`, `temp`, `system`, `information_schema`, `pg_catalog`. Reserved as a column or tenant level: `rowid`. A leading underscore is already refused, so no name can clash with a `_transect_` field.
- The refusals ticket 26 settled are now modelled too: two columns of one name; a key that holds a float, json or optional column, names an undeclared column or names one twice; and a keyed state table with an empty key. When two declarations are compared, the order of columns and of a key's columns does not matter, and the order of tenant levels does, as the specification already says.
- Derived: a table's name is always given and has no default.

**Who produced the rows.** The maintainer chose "Design it now", for the application or service, the pod or machine, the process or task, and the library or component. This ticket keeps the run id only, adds an open question, and ticket 43 owns it. Ticket 41 now waits for ticket 43. Planning stays blocked until then. After the MVP, the maintainer wants to look at OpenTelemetry, to capture trace and span ids.

### The test receiver

It lives in the Python tests, is never published, and opens each pushed file with the `duckdb` package, 2.0.1 or later, as a development dependency. The package is added when the MVP is built, not here. It must:

- accept the request above, store the whole file, and only then confirm it; confirm a repeat without storing it again; and record as a test failure a repeat whose rows differ, or a file whose run id or number is not the request's (Derived);
- when told to, for every push or for one named file: be down (refuse connections, for all), answer slowly, refuse, answer an ordinary error, or store the file and lose the confirmation;
- record every push and repeat, the rows of a file it refuses, each table's definition with its tenant levels in order, every row with its position, attribution, tenant levels and values, and the latest value for each slot of a keyed table, within each run.

### The check that shows the MVP is done

Every case passes in CI with 8 tasks of 5,000 rows and smaller limits, and then once at sign-off with 8 tasks of 100,000 rows and the default limits. Derived: the shutdown limit is 20 seconds in every process unless a case says otherwise, and a disk-limit case may lower the limit it tests.

The five cases are the maintainer's. How each is checked is Derived. How rows are compared:

- Each write has a number, unique in its run, that is also a column of the row. Every process that ends normally saves its run id, its list of writes and its counters, after its block has ended and before it exits.
- Rows are compared run by run and table by table, once every process has ended and no database file is left. A case that leaves files behind starts another parent to push them. Every row received was written, with the same values, attribution and tenant levels, and is in one file only. The **missing** rows are those written that are in no file the receiver stored.
- **Counted** is the sum of the table's `rejected_`, `lost_` and `discarded_writer_stopped` counters. For a swept run, add the rows lost that other runs' warnings give for it. Those are totals for a file, so wherever swept files are lost, each run writes one table.
- **Missing = counted** is checked for time series tables only, because a replaced keyed value is neither. Each such check also fails unless every `lost_shutdown` and `unreadable_databases` is 0, because a batch that lands late is both counted and received. Where a case expects `lost_shutdown` above 0, it checks that missing is at most counted instead.
- The limit of these checks: comparing totals cannot catch, within one table, a row counted as lost that still arrives together with another row lost uncounted, and the shutdown sub-case checks a bound, not which rows. The maintainer chose "Totals are enough" on 2026-12-08 and, asked about their note, "Fake reporter is enough": tests that need every submitted row use the fake reporter, and the client names no lost row.

1. **No loss.** A parent and 8 tasks write at a pace the queue can hold, with disk limits they do not reach, into time series and keyed state tables, with tenant-scoped (attributed and unattributed) and tenant-free rows. No time series row is missing, every slot ends with its last value, each run's files that arrived are numbered from 1 with no gap, each table's `accepted` and `stored` equal the writes made to it, every loss counter is 0, and the parent's end leaves no database file. Without a loss and below the disk limits, only a run's last file can be empty and go unpushed, so a gap is a lost file, even one whose keyed values were all replaced later.
2. **Burst.** A task writes 100,000 rows at full speed (5,000 in CI, with a queue of 500) into two time series tables. Missing = counted, at least one row arrives, and the parent's `swept_rows_lost` is 0. Once more, with a shutdown limit too short to store the queue: the block ends close to its limit, `lost_shutdown` is above 0, and missing is at most counted.
3. **Killed task.** A task writes a fixed set of time series rows at a pace the queue can hold. It waits until its snapshot shows every one stored and no loss, sends its run id through a pipe, and is killed while its last file is still open. No row is missing.
4. **Receiver faults.**
   - Down and back, slow, and losing a confirmation: no row is missing and no loss is counted. While the receiver is down or slow, writes and storing go on, and a block ends within its limit.
   - Refusing one file, once a live run's own and once a swept one: the missing rows are exactly that file's, missing = counted, and the run's next file arrives.
   - Always answering 413 for one swept file: other runs' files arrive meanwhile, and nothing is deleted unconfirmed. Once the error stops, no row is missing.
5. **Disk limits.** With the receiver down, a live run passes its own limit, and leftovers pass the root's. Writing stops before the receiver returns. At least one file was deleted at each limit, and missing = counted for each run. Once more for the live run, with one push held open and confirmed within its time limit: other files are deleted while it is held, and missing = counted.

A stuck disk write, a batch that lands late, which rows are lost at the shutdown limit, and that a row counted as evicted or lost at a disk limit is never pushed are left to the client's own unit tests.

### A worked example

A task's run is `0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17`. Its first file holds three rows. Positions 3 and 4 were earlier values for job 7, replaced in the same file.

```text
transect.file     layout_version 1, run_id 0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17, file_number 1
transect.tables   ops, request_log, {"kind":"time_series","tenant_scope":"tenant_scoped",
                    "tenant_levels":["org","env"],"columns":[
                    {"name":"path","type":"text","required":true},
                    {"name":"status","type":"integer","required":true},
                    {"name":"ms","type":"float","required":false}],"key":[]}
                  ops, job_state, {"kind":"keyed_state","tenant_scope":"tenant_scoped",
                    "tenant_levels":["org"],"columns":[
                    {"name":"job","type":"integer","required":true},
                    {"name":"status","type":"text","required":true}],"key":["job"]}

ops.request_log
_transect_position  _transect_observed_time  _transect_attribution  _transect_tenant          path  status  ms
1                   2026-12-08 10:00:00.10   attributed             {org: acme, env: prod}    /a    200     12.5
2                   2026-12-08 10:00:00.31   unattributed           NULL                      /b    500     NULL

ops.job_state
_transect_position  _transect_observed_time  _transect_attribution  _transect_tenant          job   status
5                   2026-12-08 10:00:01.02   attributed             {org: acme}               7     done
```

The push, whose confirmation is lost:

```text
POST /v1/runs/0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17/files/1 HTTP/1.1
Host: collector:8080
Content-Type: application/vnd.transect.duckdb; version=1
Content-Length: <size of the file>

<the file>

The receiver stores the file. The connection breaks before its answer arrives.
The client keeps the file, adds 1 to push_failures, logs a first warning,
and waits a random time of up to 1 second.
```

The repeat is the same request with the same file. The receiver already has file 1 of that run, so it stores nothing and answers:

```text
HTTP/1.1 200 OK
Content-Type: application/json

{"confirmed": true, "run_id": "0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17", "file": 1}
```

The client deletes the file and counts two rows of `ops.request_log` and one of `ops.job_state` as purged.

### For ticket 42, the decision record

- The client needs a small blocking HTTP/1.1 client with no TLS. Decision 0005 bans `openssl-sys`. The crate is not chosen here.
- `duckdb` 2.0.1 or later becomes a development dependency of the Python tests.
- The collector is upgraded before a client whose bundled DuckDB writes a newer storage format.
- Not measured: switching files, a push, storing large rows, and replacing a row by key. The maintainer: "If we think it'd be worth it, we can create a ticket later on to do a more thorough estimate, potentially after the MVP has been put together."
- The build must check these in the bundled DuckDB and in the Python package, because nobody has tested them. If one fails, it goes back to the maintainer.
  - Timestamps at the ends of the 64-bit range, which DuckDB may read as infinity, and years that Python's `datetime` cannot hold.
  - `-0.0`, and text that holds U+0000, come back as stored.
  - SQL keywords work, quoted, as names of namespaces, tables, columns and `_transect_tenant` fields, and no other name needs reserving, such as `memory` or the name a file is attached under.
  - Opening a closed file to count its rows, read-only, leaves its bytes unchanged and no log beside it.
  - What a failed close, or a kill while a file is being made, leaves on disk.
- After the MVP: encryption and sign-in; OpenTelemetry trace and span ids; one database, one writer and one pusher.

### How it ran

- The maintainer asked on 2026-12-08 for the same process as ticket 39: one remote Antigravity session, with Gemini models. Gemini 4 Neon (xhigh) drafted the questions there and wrote the specification change. Claude Opus 5.5 on the Mac directed it, changed two of its recommendations (the whole DuckDB file rather than Arrow, and dropping a file only on a clear refusal rather than on most 4xx answers), put the questions and wrote the plan above. Separate Claude Opus 5.5 subagents triaged every review and applied the fixes, in the plan and in the specification.
- The ticket recommends Claude Code with Opus 5.5. The coordinating agent was that; the drafting was remote, at the maintainer's request.
- No web page was read and nothing was measured. Network transfer times in the questions are estimates from general knowledge, and the throughput estimate is derived from research 34, as stated beside it.
- A new gap, producer identity, became open question 40 and ticket 43, which ticket 41 now waits for, as the maintainer chose. `CONTEXT.md`, `REVIEW.md` and tickets 41 and 42 changed to name it.

### Points to know

- **Derived, for ticket 41 to put to the maintainer:** a run keeps its place in the push line while it has nothing to push, so a run that was idle goes ahead, once, of runs that pushed since. A later run never pushes a file an earlier run found unreadable: ticket 39 settled "log, count and delete", and that "unreadable" holds for every later run is Derived.
- **Derived:** the queue's byte limit must be at least twice the maximum row size, so that eviction always ends without touching the table being written to. The defaults, 64 MiB and 256 KiB, meet it.
- **One step:** the specification now says that a rule, with the rules answering what it causes, is one step, that every trigger is answered before any rule answers a change, and that invariants are read between steps. Eviction could not be written inside the rule that accepts the row, because the pinned checker does not see a status set inside a `for` in `ensures`, a quirk the handbook already lists.
- **Derived, no answer covers it:** a time series table that declares no columns of its own is not refused.
- **Size:** the specification grew from 2,795 to about 3,670 lines.
- **Delays:** a file that always gets an ordinary error delays another run's files by one attempt and two waits, up to about 150 seconds; several such files delay them longer, and could let a disk limit be reached. Two runs in one process share one push, so a push left behind by an ended run can hold a new run's first push for up to 30 seconds.
- **Not tested:** the DuckDB behaviours listed under "For ticket 42". If one fails, it goes back to the maintainer.

### Review

Two key moments, two rounds each, 58 findings and suspicions: 46 valid, 8 valid in part, 2 invalid, 2 out of scope. C and SC are conformance findings, B and SB breakage findings; CS, BS and the rows named "suspicion" are the reviewers' suspicions.

- **Conformance:** Codex with `gpt-6-astra`, high effort, in a read-only sandbox.
- **Breakage:** `agy` with `gemini-4-neon-high`, fenced in default mode with writes denied. The evidence of its model is the flag.
- **Why these tools:** the ticket names both. Each ran on a copy outside the worktree, and every copy was unchanged afterwards.
- **Same model family:** Neon also drafted the work, at a higher effort and in another session.
- **Triage:** two separate Claude Opus 5.5 subagents, one for each key moment, which also applied the fixes. Neither wrote the work or reviewed it. Each was resumed for its second round, so there it judged findings on its own first-round fixes.
- **Changed by the coordinating agent:** it proposed the rules the second round of the first key moment adopted (one line for the push order, ticket 38's queue rule for each limit, one push for each process), which the triage agent tested before adopting. It also asked for the time series table with no columns to be listed here.
- **Not reviewed again:** the fixes for the second round of each key moment, since two rounds is the most `REVIEW.md` allows. The coordinating agent read them and reran the gates.

| Moment | Round | Finding | Claim | Verdict | Resolution |
| --- | --- | --- | --- | --- | --- |
| Answers | 1 | C1 | The loss equation counts late-landed rows twice, so it can reject a correct client and hide a lost row | Valid | Written rows are compared with received rows by number, and "missing = counted" is used only where every `lost_shutdown` is 0. Reaching the shutdown limit gets its own check, that no more rows are missing than were counted. |
| Answers | 1 | C2 | The disk-limit equation mixes replaced keyed values and losses before storage | Valid | The equation covers time series tables only, and compares every write with every refusal and loss. `stored` is no longer used. |
| Answers | 1 | C3 | One blocking thread cannot look for leftovers every 5 seconds | Valid | One thread only sends and handles the answers. A sweeping run has one more thread that looks for leftovers, opens them and keeps the root's limit. |
| Answers | 1 | C4 | The row-size formula is not marked Derived | Valid in part | The formula was shown to the maintainer, and the session transcript confirms it; only the record lacked it. The first option's preview is added, so the formula is an answer. |
| Answers | 1 | C5 | K alone cannot say which rows a killed task had stored | Valid | The task writes a fixed set of rows, waits until its snapshot shows all stored and no loss, sends its run id, and is then killed with its last file open. No row may be missing. |
| Answers | 1 | B1 | A slow push stops both disk limits from being kept | Valid | The data writer keeps the run's own limit after each stored batch, and the sweeping thread keeps the root's. Case 5 now also tests the run's limit with a push held open. |
| Answers | 1 | B2 | "The order of columns still counts" contradicts the specification | Valid | The sentence is gone: the order of columns means nothing, and the order of tenant levels counts. Columns in the file are read by name. |
| Answers | 1 | B3 | The queue's byte rule can evict and then refuse, and its unit is unclear | Valid | Refusal is decided first, for every limit the row would pass. Otherwise rows are evicted by bytes if the byte limit would be passed, and by rows if not. |
| Answers | 1 | B4 | The equations of cases 2, 3 and 5 fail a correct client or hide a lost row | Valid | As C1, C2 and C5. Swept warnings give totals for a file, so a run whose swept files are lost writes one table. |
| Answers | 1 | B5 | The row-size formula goes beyond the record, and "Measured the same way" refers to nothing | Valid in part | As C4: the missing preview is added. That only stored tenant values count stays Derived, from ticket 38. |
| Answers | 1 | B6 | The client and receiver cannot be built apart from the text | Valid | Only names of settings and snapshot fields are placeholders now. The text gives the JSON keys and values, SQL types, joining of the address, unknown keys, a mismatched file, and no log beside a pushed file. |
| Answers | 1 | B7 | Not waiting for a push replaces a ticket 39 rule silently, and late answers have no rule | Valid | The text says it replaces ticket 39's Derived rule for a run without a final push. An answer after the run has ended changes nothing, and the next sweep pushes the file again. |
| Answers | 1 | B8 | A refused swept file that cannot be read has no row count | Valid | A sweeping run opens each leftover and counts its rows before pushing it. One it cannot open is an unreadable database and is never pushed. |
| Answers | 1 | B9 | Timer start unmarked, no minimums, batch cap above a small file limit, sweeping not tied to the final push, process or run | Valid | The timer's start is marked Derived, new times and sizes must be above zero, and a batch is capped at the file size limit if smaller. The last look needs a final push, and the answer's "each process" stands: what two production runs in one process do is a question for the maintainer. |
| Answers | 1 | B10 | Turns between locations and three looks at the end are more than the MVP needs | Valid in part | The end now has one last look. A rule between runs is still needed for a file that always fails, so a run whose last attempt failed now waits until no other run has a file to push. |
| Answers | 1 | CS1 | "The table that then holds most" could select the empty table being written to | Valid | "Most" counts queued rows only, not the new one. |
| Answers | 1 | CS2 | The verbatim record cannot be checked against the dialogs | Valid in part | The row-size preview was checked against the session transcript. The other answers were not checked again. |
| Answers | 1 | BS1 | The row-size option behind "Measured the same way" is not recorded | Valid | As C4. |
| Answers | 1 | BS2 | DuckDB and Python may not hold every timestamp | Valid | Not tested. Added to the checks under "For ticket 42". |
| Answers | 1 | BS3 | DuckDB may not keep `-0.0` | Valid | Not tested. Added to the same list. |
| Answers | 1 | BS4 | Opening a closed file again may change its bytes | Valid | The receiver goes by run id and file number and never compares bytes, and the test receiver compares rows. The read-only opening is on the list. |
| Answers | 1 | BS5 | Other DuckDB names may need reserving | Valid | Not tested. Added to the same list, and a name that fails goes back to the maintainer. |
| Answers | 2 | C1 | The short-shutdown check can pass with an uncounted missing row | Valid | That sub-case now checks only that the block ends close to its limit and that `lost_shutdown` is above 0. Which rows are lost there is left to unit tests. |
| Answers | 2 | C2 | A refused file that stays on disk can be counted by two runs | Valid | Each "missing = counted" check now also fails if a failed delete was logged. |
| Answers | 2 | C3 | Two runs in one process may push at once, against the recorded answer | Valid | They share one push at a time and one wait. A push left behind by an ended run counts until it stops. |
| Answers | 2 | C4 | Steady healthy traffic can shut out a failed run for ever | Valid | Runs wait in one line in each process, and go to the back after every attempt, whatever its outcome. |
| Answers | 2 | B1 | A failed oldest run is passed by newer ones until a disk limit deletes it | Valid | As C4. After an outage it still waits for the runs already in line, but new ones join behind it. |
| Answers | 2 | B2 | The byte rule refuses a large row from an empty table | Valid | The new row no longer counts when the fullest table is found. The byte limit must be at least twice the maximum row size, so that eviction always ends without touching the table being written to. |
| Answers | 2 | B3 | Sweeping work in progress when a run ends has no rule | Valid | It is treated like a push left behind. A delete in progress is waited for inside the limit, or its loss would go uncounted. |
| Answers | 2 | B4 | A refused or confirmed file can be deleted at a disk limit and counted again | Valid | Such a file is finished for that run. At a disk limit finished files go first, and are never counted as a loss again. |
| Answers | 2 | B5 | A parent's own refused file is counted twice if that parent is swept | Valid | Only warnings from other runs are added. |
| Answers | 2 | B6 | Case 1 misses dropped keyed writes and wrong tenants | Valid | Case 1 compares `accepted` and `stored` with the writes made, for every table. Attribution and tenant levels are compared for every received row. |
| Answers | 2 | BS1 | A file killed while being made may be empty or unreadable | Valid | One that opens and holds no rows is deleted quietly, and one that cannot be opened is an unreadable database. What a kill leaves at that moment is on ticket 42's list. |
| Specification | 1 | SC1 | An own refused file counts its rows lost at once, so if its delete fails a later sweeper sees it as empty and deletes it unpushed. | Valid | `RefuseFile` now only marks the file and keeps its reason (`refusal_reason`); `DeleteFinishedFile` counts the rows and logs the `RefusedFileWarning` when it deletes the file (Derived, matching the answer's preview "delete file 1, count its rows lost, log a warning"), so a survivor keeps its stored rows for a later run. Ticket 39's reason against counting at the delete (rows "look delivered" below the confirmed position) no longer applies, because a confirmation now covers a whole file and `confirmed_position` is only a snapshot figure. |
| Specification | 1 | SC2 | The re-entry branches read resulting state and never fire, and `BeginPushFile` moves a claim to the back when an attempt starts, not when it ends. | Valid | Both branches are removed, and `line_order` is stamped from `push_turn` when the claim is made and in `ConfirmFile`, `RefuseFile` and `FailPush`. Derived and stated in S and T40: a run keeps its place while it has nothing to push, so an idle run goes ahead once of runs that attempted since (question for the maintainer). |
| Specification | 1 | SC3 | `OneDataWriter` forbids any other thread in a claimed location, contradicting the separate pusher thread, and the non-blocking promise is only guidance. | Valid | `OneDataWriter` now excludes other runs and lets the holder's own threads share the claim. The maintainer's "thread of its own, never blocks a write or stops storing" is now `@guarantee PushingNeverHoldsUpStoring`. |
| Specification | 1 | SC4 | The burst oracle passes when a row counted as evicted is delivered while another row of the same table is lost uncounted. | Valid in part | The counterexample passes, but counters name no rows and a write returns nothing, so within one table it looks the same as a correct count; the per-table compare catches it across tables. T40 now says so and leaves to unit tests that an evicted or limit-deleted row is never pushed. |
| Specification | 1 | SC suspicion | Invariants may fail between a rule and the rules answering it, since cascade atomicity is undefined. | Valid | S now states under Rules that a rule and the rules answering what it causes are one step, with invariants read between steps (Derived). The module already assumed this in `FinishClosing`. |
| Specification | 1 | SB1 | `AcceptRowByEvicting` creates the new row while evicted rows stay queued, so the queue limits fail and those rows can be taken or miscounted. | Valid | Evicting inside the accepting rule fails the pinned checker, which does not see a status set inside an `ensures` `for` and then reports `lost_evicted` unreachable (tested). The per-row rule stays, and the new one-step convention makes its evictions part of the write's step, so no state between steps passes the limits. |
| Specification | 1 | SB2 | A task without a final push can end after a refusal before the delete, and a sweeping parent then counts the file again or delivers counted rows, with no failed delete logged. | Valid | Fixed with SC1: nothing is counted until the delete, so a file that survives is counted only by the run that deletes it, and `ready_to_end` keeps correction 6. T40 drops "no failed delete was logged" and its "counted twice" reason, since no path now counts a surviving file. |
| Specification | 1 | SB3 | `FailDeleteFile` can fire on an uninspected swept file at the root limit, so that file is passed over unopened. | Valid | The inspection condition moved into `Claim.is_next_at_limit`, so the delete and the failed delete share one predicate. The separate `requires` in `DeleteSweptFileAtLimit` is gone. |
| Specification | 1 | SB4, shutdown | The short-shutdown burst checks no received row, so dropping every stored row passes. | Valid | T40: where a case expects `lost_shutdown` above 0 it checks that missing is at most counted, and the burst sub-case says so. |
| Specification | 1 | SB4, Case 1 | Silently dropping an early file whose keyed slots are overwritten later passes Case 1. | Valid | T40 Case 1 checks that each run's files arrived numbered from 1 with no gap, under disk limits it does not reach. By the rules, a file closes mid-run with no rows only at a disk limit, so otherwise only the last file can be empty. |
| Specification | 1 | SB5 | A process-wide retry limit with per-confluence bounds can fall below one confluence's first wait or shrink, unmarked. | Valid | Derived clamp in `FailPush`: the limit doubles from where it is, kept within the failing confluence's `retry_initial_wait` and `retry_max_wait` (new black box `max_duration`). `OnePushAndWaitPerProcess`, `RetryWaitWithinBounds` and T40 say the same. |
| Specification | 1 | SB6 | Several Derived items lack markers, and the re-entry logic is unmarked and incomplete. | Valid in part | Markers added in `HostProcess`, `FailPush`, `WholeFilePush` and `ThreeOutcomes`; the process-wide push and wait rightly stay unmarked as the maintainer's answer. The re-entry logic is removed under SC2. |
| Specification | 1 | SB7 | The unreadable rules clear `has_log` on files that failed to open. | Valid | Nothing reads it there, since every reader gates on `readable` or the warning. Removed from `MarkUnclosedSweptFileUnreadable` and `MarkFileUnreadable`. |
| Specification | 1 | SB8 | CONTEXT.md omits ticket 43 among tickets with no research file, the glossary's "closed on age or size once sealed" reverses cause, and ticket 42's list omits ticket 43's layout. | Valid | All three confirmed, but none of the three files is one this triage may change, so none is applied. Suggested: CONTEXT.md "Tickets 38, 40 to 42 and 43"; glossary "closed on age or size, which seals it for pushing"; ticket 42 "the hand-over's format and protocol and what it says about its producer, and what the test receiver must do, from tickets 40 and 43". |
| Specification | 1 | SB suspicion, gates | The spec gates were not run, so the author's clean results are unverified. | Invalid | After these fixes `just check-specs` and `just analyse-specs` both report no diagnostics and no findings. `check-docs` was not run in this triage. |
| Specification | 1 | SB suspicion, DuckDB | The DuckDB edge cases were not tested. | Out of scope | Owned by the build: T40 "For ticket 42" already lists them as checks the build must make. |
| Specification | 1 | Unreadable files (from the brief) | An own unreadable file counts its rows at discovery, so if it survives and a later run can read it, its rows are counted and could be delivered. | Valid in part | No double count arises today only because `readable` stays false for every later run, as ticket 39 settled. Left unchanged and put to the maintainer as a question. |
| Specification | 2 | SC5 | A late answer to a push left behind neither starts nor resets the process-wide wait, so another run can retry at once after a late failure. | Valid | `IgnoreLatePushFailure` now starts or lengthens the wait with the same clamp as `FailPush`, and `IgnoreLateConfirmation` and `IgnoreLateRefusal` end it (Derived). They touch only `HostProcess` fields and the claim's `pushing_file`, so no counter, file or log of the ended run changes; T40 says the same under work left behind. |
| Specification | 2 | SC6 | The done check still passes when, within one table, a row counted as lost arrives while another goes missing uncounted, and the shutdown sub-case checks only a bound. | Valid in part | Confirmed for both cases, but closing the gap needs the client to name each lost row, which is the maintainer's choice. As directed, the check keeps its shape, and T40 now states the limit plainly and names a test-only record as the option. |
| Specification | 2 | SB9 | `FinishClosing` can fire after a delete removes a run's last file but before `LoseStoredRow` or `PurgeFileRow` answer, so totals miss rows and counters change after the end. | Valid | The one-step convention under Rules now says that within a step every emitted trigger is answered before any rule answers a change. `FinishClosing` listens for a change, so it ends the run only after those rows are counted or purged, and its comment says so. Counting inside the deleting rule was not an option: the checker cannot see a status set inside an `ensures` `for`. |
| Specification | 2 | SB10 | A failed delete recorded while a file was unfinished survives its confirmation or refusal, so the finished file is skipped at the clean end and passed over at a limit. | Valid | Every rule that makes a file finished for a run now clears `delete_failed_by`: `ConfirmFile`, `RefuseFile`, `MarkFileUnreadable`, `MarkClosedFileUnreadable`, and `FinishOpeningSealedFile` when the file holds no rows. The field now means a failed delete since the file became finished, so only a failure of the finished file passes it over. |
| Specification | 2 | SB11 | `BeginClosing` ends the process-wide wait while the closing run is still draining, so another run's push slips in and can re-arm the wait. | Valid | `BeginClosing` ends the wait only if the run can already push, and the new `EndPushWaitForFinalPush` ends it when `can_start_push` becomes true for a closing run (Derived). Later failures still wait as before, and the run still ends at its shutdown limit. |
| Specification | 2 | SB12 | No rule can mark unreadable a swept file that was already opened and counted, so it blocks that run's later files for good. | Valid | `MarkOwnCleanFileUnreadable` became `MarkClosedFileUnreadable`, which also covers a swept file this run has inspected. It counts an unreadable database and logs it, and only an own file's rows are counted, as ticket 39 settled for swept files. |
| Specification | 2 | SB suspicion, gates | The spec gates were not run on the round-1 edits. | Invalid | After the round-2 fixes, `just check-specs` and `just analyse-specs` both report no diagnostics and no findings. |
| Specification | 2 | SB and SC suspicion, DuckDB | The DuckDB edge cases remain unverified. | Out of scope | Owned by the build: T40 "For ticket 42" already lists them as checks the build must make. |

### Gates

- Baseline: `just check` on the untouched worktree at `08a3675` ended "All checks passed and the worktree is unchanged."
- After the work: `just check-specs` and `just analyse-specs` report "no diagnostics and no findings", and `just check` ended "All checks passed and the worktree is unchanged."
