# What one writer for every process measured

- **Question:** what does one writer on a root (decision 0014) gain and cost, in files, bytes, transactions, throughput, threads and memory, and what happens at a change of writer, at an end and at a start with leftovers.
- **Who ran it:** the build of decision 0014, on 2026-12-27.
- **What this file is:** the build's own record of its figures. Sections 1 to 10 describe the client as it is built, at commit `cf96da3`, whose code `a562846` restored. Sections 11 to 13 describe a trial that was taken out, and two other ways that were only tried by hand. Section 14 is the proof at the end of the build, on 2026-12-28.
- **How far to trust it:** one machine, synthetic rows and a receiver on the loopback interface. Each section names its number of runs where it was more than one. No real application's rows were measured, and nothing ran on macOS. The programs and their raw output were scratch and are not kept, so a figure can be repeated only from its description here. Nothing here is a decision.

Taken on a shared 4-CPU x86_64 Linux virtual machine (Intel Xeon, 2.10 GHz, 16 GB, kernel 6.18).
The machine was otherwise idle, except where a section says so. Every figure comes from the
**release wheel**, installed in a virtual environment of its own with Python 3.14, except where a
section says otherwise. Every process is an interpreter of its own. The receiver is the tests'
receiver with its layout check switched off, so that its work does not take CPU from the client.

"Small row" means an integer and a 4 to 7 letter status, in one time series table without a
tenant. Limits are the defaults unless a section says otherwise.

## 1. One writer against one root for each process

Same code, same file format, same settings. The only difference is how many writers there are:
nine processes on one root, or each of the nine on a root of its own. It is not a comparison
with the earlier per-process build.

Transactions are committed batches. They were counted from outside: a preloaded library logged
every `fsync` of a file's log, and two for each file were taken off (one makes the layout, one
marks the checkpoint). Five batches written on purpose gave exactly five.

| Workload | Writers | Files = requests | Bytes pushed | Transactions |
| --- | --- | --- | --- | --- |
| Done check, CI scale: 9 x 5,000 mixed rows (3 runs) | 1 | 2 | 3,170,304 | 11 to 12 |
| | 9 | 9 | 14,266,368 | 45 |
| | **ratio** | **4.5** | **4.5** | **about 4** |
| Done check, sign-off scale: 9 x 100,000 mixed rows (2 runs) | 1 | 1 | 6,828,032 | 221 to 222 |
| | 9 | 9 | 14,266,368 | 900 |
| | **ratio** | **9** | **2.1** | **4.1** |
| Low rate: 9 x 10 rows/s for 12 min, default limits | 1 | 3 | 3,969,024 | 4,876 |
| | 9 | 27 | 28,643,328 | 36,124 |
| | **ratio** | **9** | **7.2** | **7.4** |
| 9 x 100 rows/s for 60 s, files of 15 s | 1 | 4 | 4,243,456 | 574 |
| | 9 | 40 | 42,434,560 | 4,992 |
| | **ratio** | **10** | **10** | **8.7** |

No row was refused or lost in any of them. The done check's writes are paced (1,000 rows, then
a wait until they are stored), so its transactions follow that pace. The two low-rate rows are
nearer to a real application. Both shapes of a low-rate row ran side by side; the 12-minute one
also ran beside the start of the mutation run, which cannot change its counts much.

### One writer pushes MORE bytes when processes write a lot

The smallest closed file is 1,060,864 bytes, whatever is in it. Sharing that is where the saving
comes from. But rows of several runs lie mixed in a shared file, and then the positions, the
numbers and the statuses compress worse. Small rows, 8 writing processes, one file age or less:

| Rows from each process | One root: files, bytes | Eight roots: files, bytes | Bytes, one / eight |
| --- | --- | --- | --- |
| 1,000 | 1, 1,060,864 | 8, 8,486,912 | 0.12 |
| 10,000 | 1, 1,323,008 | 8, 8,486,912 | 0.16 |
| 50,000 | 1, 3,682,304 | 8, 8,486,912 | 0.43 |
| 100,000 | 1, 6,565,888 | 8, 8,486,912 | 0.77 |
| 200,000 | 2, 14,442,496 | 8, 10,584,064 | **1.36** |
| 400,000 | 3, 28,086,272 | 8, 16,875,520 | **1.66** |

- Break-even is between 100,000 and 200,000 small rows from each process in one file's life. At
  the default age of 5 minutes that is roughly 330 to 670 rows a second from each of 8 processes.
- Bytes a row: 8.6 in a file of 1.56 million rows from 8 runs, 2.8 to 3.4 in a file of 1.6 million
  rows from one run. Five files of one run, made again with the client as reviewed at the end of the
  build, were 4,468,736 bytes twice and 4,730,880 three times (2.8 and 3.0 a row). The 3.4 is the
  "before" of section 12's first table, 5,517,312 bytes, from another set of runs.
- What sorting would give, tried on that 8-run file (13,381,632 bytes) by copying its table:
  copied in the same order 10,498,048; each 4,096 rows sorted by run and position 10,235,904; the
  whole file sorted by run and position **3,682,304**. So sorting each batch does not help, and
  only a rewrite at the close would. Nothing was changed.

## 2. Throughput, and what limits it

1,600,000 small rows in all. A writing process waits 1 ms when its queue is nearly full, so
nothing is refused. Time from the first write until every row is stored. Three runs each.

| Processes that write | Rows/s | Writer's DuckDB thread, CPU s | Writer's `transect` thread, CPU s | Elapsed s |
| --- | --- | --- | --- | --- |
| The writer itself, no sender | 336,000 to 353,000 | 3.7 | 0.3 | 4.5 to 4.8 |
| 1 sender | 340,000 to 356,000 | 3.5 | 0.8 to 1.4 | 4.5 to 4.7 |
| 2 senders | 348,000 to 377,000 | 3.6 | 0.8 | 4.2 to 4.6 |
| 4 senders | 330,000 to 361,000 | 3.7 to 3.9 | 0.8 to 0.9 | 4.4 to 4.9 |
| **8 senders** | **343,000 to 352,000** | 3.7 | 0.8 | 4.6 to 4.7 |
| 8 roots, 8 writers | 872,000 to 899,000 | 0.4 each | 0.03 each | 1.8 |

- **The store is the limit.** The rate is the same with 0, 1 or 8 senders. The one thread at work
  in DuckDB is busy for about 80% of the time, and each of 8 senders spends about 3.4 s of 4.6
  waiting for room. The socket and the runtime thread take 0.8 s of CPU, under 20%.
- One writer costs throughput: eight stores in parallel are 2.5 times as fast on four CPUs.
- A dev build, in which DuckDB is not optimised, stored 39,000 to 51,000 rows/s.
- Closed files at that speed: 13.4 to 15.0 MB after about 1.5 million rows, though a file closes
  at 25 MiB on disk, most of which is log. That is about 13 files and 200 MB a minute. A file can
  also pass the limit: random payloads gave one of 44.6 MB, because small rows came before them.

## 3. Threads and memory

| | OS threads | RSS, MiB |
| --- | --- | --- |
| Interpreter that imported the package | 1 | 27 |
| Writer, idle for less than 10 s | 4: Python, `transect`, `transectpy-log`, one blocking | 30 |
| Writer, idle for more than 10 s (sampled at 12, 15 and 25 s) | **3**: Python, `transect`, `transectpy-log` | |
| Writer, storing small rows | 4 to 5 | 83 to 91; peak 117 to 129 in section 2 |
| Writer, storing 150 MiB of random payload, no push | 5 | peak 227 |
| Writer, the same with a push of a 26 to 45 MB file in flight | 5 | **peak 300** |
| Writer, only pushing afterwards | 5 | 157 |
| Writer, idle again | 3 to 5 | 127 (it is not all given back) |
| Sender, idle or sending small rows | 3: Python, `transect`, `transectpy-log` | 30 to 32 |
| Sender, sending the payloads | 3 | peak 83 |

The client has two threads of its own, `transect` and, in Python, `transectpy-log`. A blocking
thread ends after 10 s without work. The second blocking thread comes while a step on the disk overlaps another blocking call.
In the payload run the receiver took 1.5 s for each push, so the closed files passed
`run_disk_limit` (100 MiB) and 1,152 rows were deleted and counted in `lost_after_store`.

### Large values that compress well

Measured by hand with Python `duckdb` 2.0.1 and the store's own settings and statements, one
thread and a 128 MiB memory limit. The rows were a few texts, repeated, so that the file stayed at
about 1 MiB. The last column says who measured: the review that found the defect, or the change that
fixed it. The figures of the review alone were not measured a second time:

| Rows | What failed, and when | Measured by |
| --- | --- | --- |
| Time series, 240 KiB each | The checkpoint after the commit that brought 223 MiB of values. The commit itself was durable. | The fix |
| Time series, 128 KiB each | The same, at 448 MiB (the fix) and at 240 MiB (the review). | Both |
| Time series, 64 KiB or less | Nothing, in 7,500 rows or more. | The review |
| Keyed, 240 KiB each | Replacing a slot, with 105 MiB of values in the table. | The review |
| Keyed, 100 KiB each | The same, with 93 MiB. | The review |
| Keyed, 32 KiB each | Nothing, in 30 batches (7,500 rows). | The review |

The fix opened the two time series files again. With 128 MiB both failed again. With 192 MiB
(240 KiB rows) or 256 MiB (128 KiB rows) every row was there. So the client closes a file at 64 MiB
of values in rows larger than 8 KiB, and replays a log with up to 1 GiB. Both limits were chosen with
room to spare, not measured as the best ones.

## 4. An ordinary change of writer, beside 8 busy tasks

Nine processes on one root, default limits (`shutdown_timeout` 2 s). The writer's block ends
while all nine write, a sender takes over, and a new process joins, so there are always 8. Ten
changes for each row. "Received" is the count of rows in the receiver's files at the end.

| Rows/s of each process | Receiver | Accepted = stored = received | `lost_store_failed` | `lost_shutdown` | Refused | Writer's end, s | All store again after, s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1,000 | up | 98,566 | 0 | 0 | 0 | 0.02 to 0.03 | 0.04 to 0.05 |
| 1,000 | down | 282,548 | 0 | 0 | 470 | 1.95 | 2.3 to 2.4 |
| 5,000 | up | 498,975 | 0 | 0 | 0 | 0.03 to 0.06 | 0.05 to 0.08 |
| 5,000 | down | 1,344,876 | 0 | 0 | 81,007 (5.7%) | 1.95 | 2.3 to 2.4 |
| As fast as it can | up | 3,059,340 | 0 | 0 | see below | 0.36 to 0.64 | 0.7 to 1.1 |
| As fast as it can | down | 3,306,120 | 0 | 0 | see below | 1.95 to 1.96 | 2.7 to 3.5 |

- **No accepted row was lost in 60 changes.**
- With the receiver up and an ordinary load, nothing was refused either. With it down, the old
  writer holds the lock for its whole limit, and the senders' queues of 10,000 fill if they get
  more than about 4,000 rows/s.
- At 1,000 rows/s the refusals (0 to 222 in a change) were all in the process that had just become
  the writer: the backlog of 8 senders fills its queue, and its own writes find no room. This was
  seen in a second run that counted by role.
- "As fast as it can" has no pause at all and refuses 95% of its writes also between changes
  (60.8 of 63.8 million), so its refusals say nothing about the change.

**Large rows, written as fast as they can.** Measured on 2026-12-28 with the release wheel. The receiver was
down and `final_push` was off. A writer that writes nothing ends its block after 3 s, while
senders write equal rows for 6 s without a pause. Then all of them end at the same time.

| Senders and bytes of a row | Runs | Writer's end, s | `lost_store_failed` | `lost_shutdown` |
| --- | --- | --- | --- | --- |
| 2, 20,000 | 5 | 0.51 to 0.62 | 0 | 0 |
| 2, 200,000 | 3 | 0.74 to 0.75 | 0 | 0 |
| 8, 20,000 | 3 | 0.80 to 1.09 | 0 | see below |
| 8, 200,000 | 3 | 1.31 to 1.43 | 0 | see below |

So the change itself cost no row. A review had seen `lost_store_failed` with 2 senders and rows of
20,000 bytes; that did not come again, also not in 3 runs of a dev build (1.21 to 1.38 s).
With 8 senders that end at the same time, 6 of them did not get their last rows to a writer
within their own 2 s, in every run. Each counted what it still held (2,934 to 3,354 rows of 20,000
bytes, or 335 of 200,000) as `lost_shutdown`. In the dev build one of the 2 senders did.

A full queue without a change of writer was seen while the done check was built, with its burst: nine
processes write 5,000 rows each as fast as they can, with a queue of 500 rows. In 5 of 12 such bursts
none of the writer's own 4,998 burst rows was accepted. Every refusal was counted.

## 5. How long the end of a writer takes

Default limits, 7 runs each, median and range in seconds. The first column has `final_push` off,
so it is the reading after `Closing`, the last store, and the close of the file.

| Senders | `final_push` off | `final_push` on, receiver up | Rows lost |
| --- | --- | --- | --- |
| 0 | 0.013 (0.013 to 0.014) | 0.018 (0.017 to 0.021) | 0 |
| 1, idle | 0.013 (0.013 to 0.017) | 0.018 (0.017 to 0.018) | 0 |
| 8, idle | 0.015 (0.015 to 0.020) | 0.021 (0.020 to 0.024) | 0 |
| 1, 1,000 rows/s | 0.016 (0.014 to 0.018) | 0.021 (0.019 to 0.024) | 0 |
| 8, 1,000 rows/s each | 0.020 (0.019 to 0.023) | 0.024 (0.023 to 0.028) | 0 |
| 1, full speed | 0.102 (0.073 to 0.104) | 0.103 (0.085 to 0.122) | 0 |
| 8, full speed | 0.407 (0.343 to 0.535) | 0.460 (0.317 to 0.542) | 0 |
| 1, frozen (SIGSTOP) | 0.574 (0.569 to 0.577) | 0.579 (0.577 to 0.584) | 0 |
| 8 idle, one of them frozen | 0.576 (0.574 to 0.581) | 0.581 (0.579 to 0.583) | 0 |
| 8 at 1,000 rows/s, one frozen | 0.573 (0.572 to 0.577) | 0.580 (0.578 to 0.588) | see below |

A frozen sender adds about 560 ms. Of 40 more ends with one of 8 busy senders frozen, 10 cost the
**frozen** one 1 to 28 rows (`lost_store_failed`), and none cost another sender a row.

## 6. The end of a run whose files cannot be pushed

Default limits, `final_push` on, 5 runs each.

| Case | End, s | Rows lost | Files left |
| --- | --- | --- | --- |
| Connections refused, 1 file | 1.951 to 1.953 | 0 | 1 |
| Connections refused, 3 files | 1.952 to 1.953 | 0 | 3 |
| The receiver takes the file and never answers | 1.951 to 1.953 | 0 | 1 |
| Connections refused, 8 busy senders | 1.951 to 1.952 | 0 | 1 |

The whole `shutdown_timeout` less the 50 ms that the runtime thread keeps back, and never more.

## 7. A start with 200 leftover files

200 closed files, 202 MiB in all, and rows written from the first moment. Files with 100 and with
20,000 rows each behaved the same, except for two runs of 5.3 and 5.4 s with 20,000. The files were
in the page cache.

| Rows/s | First row stored after | Refused by then |
| --- | --- | --- |
| 1,000 | 4.1 to 4.3 s | 0 |
| 10,000 | 4.2 s (once 5.4 s) | 31,600 to 32,200 (once 43,900) |
| As fast as it can | 4.3 to 5.3 s | the queue is full |

- `establish` itself takes 1 ms. Recovery takes about 21 ms a file. Without leftovers the first
  row is stored after 0.08 to 0.15 s.
- **So the queue of 10,000 fills if the process writes more than about 2,400 rows/s during the
  start.** Every refusal was counted.
- With the receiver up, all 200 were pushed 5.2 to 5.3 s after the start at the two lower rates.
- Nothing was unreadable and no leftover row was lost.

## 8. Build and size

- Wheel: 22,498,677 bytes. The extension inside is 68,402,832 bytes.
- `just wheel-smoke` with everything built takes 3.6 s.
- A cold build of the test profile with DuckDB took 641 s here (the baseline of `just mutants`),
  beside the light load of section 1's 12-minute run and section 9.

## 9. Against the real receiver (transect-firth)

`transect-firth serve` from the worktree at `a2c2eb5`, on a free port. The main run stored 17 files:
17 x 201, and 200 for the one repeat. Its case 4 held one row less than meant, because its second
row had a float that is not finite, which the client refused as invalid. Case 4 was run again with
a finite one (1.5), on a server of its own: 1 x 201, 2 rows. No other status occurred in either.

| Case | Answers | What was stored |
| --- | --- | --- |
| Nine processes on one root, 90,000 mixed rows, files of 1 s | 5 x 201 | 5 files of 1,585,152 bytes, 9 producers in the first. The done check's comparison passed on the stored files: every row once, and no loss |
| A confirmation lost on its way (a proxy dropped the answer) | 201, then 200 | 1 file. The client counted 1 failed push, then 500 rows purged, and 0 lost |
| Two senders write one keyed slot, and the writer writes nothing | 201 | 1 row (the later run's) and 2 producers: the replaced run's producer row stays. The file is named for the writer's run, which has no producer row. It is accepted |
| Every column type, U+0000, -0.0, the smallest integer, a value left out, a tenant and none | 201 | 2 rows, as written, in the second run; read back from the stored file |
| 150 MiB of random payload | 7 x 201 | 6 files of 26,488,832 bytes and one of 7,614,464. 0.3 to 0.5 s each |
| A writer killed with SIGKILL | 2 x 201 | The dead writer's file, recovered, with its 4,000 rows under its own run id, and the next writer's with 1,000 |

## 10. Mutation testing (`just mutants`)

`just mutants --shuffle`, stopped at its limit of 90 minutes: **63 of 877 mutants (7%)**, taken
at random over all modules. The build took 641 s, and a mutant takes 25 to 185 s. So this is a
sample, not a report on each module: 23 of the 35 files have two
results or fewer, and 12 have none: `config`, `consumer`, `fake`, `files_root`, `runtime`, `sender`,
`sender_in_flight`, `store_error`, `value`, `wait` and the two `lib.rs`.

| Result | Mutants |
| --- | --- |
| Caught by a failing test | 40 |
| Caught because the tests were not over after 151 s | 15 |
| Survived | **2** |
| Do not compile | 6 |

A second run of 13 minutes, `just mutants -F 'Client::close|Client::max_row_size|HostLog::wake|longer_than'`,
covered four functions that changed last in the core: 9 mutants, 6 caught, 1 survived, 2 do not compile. It also took
in three mutants that the filter does not name, and the survivor is one of those. `longer_than` has
only one mutant, which does not compile, so mutation testing says nothing about it.

Survivors by module:

| Module | Mutant | What it means |
| --- | --- | --- |
| `connections.rs:435` (424 then) | `table` left out of a `TableDelta` in `Peer::news` | Nearly the same behaviour: the line is in the empty delta that the news is compared with, and not in the one that is sent. With table 0 there, the writer also sends deltas of 0 for the other tables, which add nothing |
| `files.rs:130` then | `&&` to `\|\|` in `DataFile::store` | The line has changed since, and the mutants of the new one are caught. `a_failed_batch_is_counted_and_the_next_is_stored` now also says that the file stays open when a batch fails and the store still answers |
| `files.rs:230` (214 then) | the arm for a file that closed well, in `DataFile::close` | Nearly the same behaviour: the file is opened again and its rows are counted again |

### One module at a time

At the end of the build, on 2026-12-27 and 28, `just mutants -f <file>` ran for each of these with
nothing else on the machine, each run stopped after 45 minutes at most, and further runs for what was
left. A test run was given up after 100 s, or 150 s in the first run. Every mutant of the first five
files was tried; of `files.rs` only those of `FileName::parse` and of `store`, `add`, `record` and
`close` in `DataFile`. Each run began with 9 to 11 minutes of building.

Later on 2026-12-28 `DataFile::record` took over the counting of rows from the store. The nine mutants
of `store`, `add`, `record` and `close` were then tried again on the new code, with the three of
`Store::store` and `Store::answers`. The nine had the same results as before, so the row of `files.rs`
stands.

| Module | Mutants | Caught by a failing test | Not over in time | Do not compile | Survived |
| --- | --- | --- | --- | --- | --- |
| `consumer.rs` | 43 | 18 | 24 | 1 | 0 |
| `runtime.rs` | 8 | 0 | 7 | 1 | 0 |
| `sender.rs` | 10 | 2 | 7 | 1 | 0 |
| `sender_in_flight.rs` | 25 | 16 | 7 | 2 | 0 |
| `connections.rs` | 46 | 22 | 19 | 4 | 1 |
| `files.rs`, in part | 12 | 6 | 3 | 2 | 1 |
| `store.rs`, in part | 3 | 3 | 0 | 0 | 0 |

- **The two survivors are those of the table above** that change nearly nothing.
- **`sender_in_flight.rs` had two more at first**, `>` to `>=` at the size of the largest row (line 52)
  and at the size of a full frame (line 71). A test now has a row and a frame of exactly those sizes.
- **One mutant was judged by hand.** `connections.rs:435` survived one run and was caught in the next, by
  `a_run_has_one_thread_of_its_own`. That was the test's fault: a new thread has the name of the one that
  started it until it takes its own, so the test could count two. It waits for one now.
- **The machine never had more than 6 GiB in use,** looked at every 5 s.

A mutant of `row.rs:154` (`fits_column` always false) made a test take 13.9 GB and the kernel
killed it. The rest of the run went on.

## The trial that was taken out

**Nothing in sections 11 to 13 is in the client.** Commit `cfda8e8` sorted a shared file by run when
it closed, and commit `a562846` took that out again. Section 11 measures its first version, section
12 the version that was committed, and section 13 two other ways that were never built. In
sections 11 and 12 "now", "after" and "chosen" speak of the trial, and "before" of the client as it is. "A
second set of runs" was made by the build's own review of the trial.

## 11. A file that several runs share, sorted when it closes: the first version

Taken later on 2026-12-27, on the same machine. It was slower by then (the old wheel stored
255,000 rows/s and not 345,000), so every "before" here was measured again beside its "after",
except where it says so. "Before" is the wheel of sections 1 to 9 and "after" is the release
wheel with the change.

The change: at the close, in one transaction, each time series table that holds more than one
run is rewritten in the order of run and position. DuckDB's `checkpoint_threshold` is 64 MiB
and not 16 MiB, so that no row is in the file itself until then. Sections 1, 2 and 3 above
describe the client before it.

### Where a mixed file loses

One file of 1,568,768 small rows from 8 runs, bytes of each column by the offsets in
`pragma_storage_info` (about 2 MB more of the mixed file was free blocks):

| Column | Mixed | Sorted |
| --- | --- | --- |
| `_transect_observed_time` | 3,470,392 | 2,351,088 |
| `number` | 2,845,256 | 144,504 |
| `_transect_position` | 2,479,304 | 47,736 |
| `status` | 876,496 | 706,544 |
| `_transect_attribution` | 353,248 | 419,584 |
| `_transect_run_id` | 198,608 | 448 |
| **The file** | **13,119,488** | **3,944,448** |

### Which way of rewriting works (the store imitated in Python, one thread, 128 MiB)

| Way | Rows in the file | Closed file | Close, s |
| --- | --- | --- | --- |
| Checkpoint at 16 MiB, no rewrite (as before) | 1,576,960 | 12,595,200 | 0.19 |
| Checkpoint at 16 MiB, one rewrite | 1,576,960 | 12,333,056: **it does not shrink** | 1.13 |
| Checkpoint at 16 MiB, rewritten twice with a checkpoint between | 1,576,960 | 4,206,592 | 1.54 to 1.90 |
| No checkpoint until the close, no rewrite | 413,696 | 2,895,872 | 0.12 |
| **No checkpoint until the close, one rewrite (chosen)** | 413,696 | **1,323,008** | 0.24 to 0.27 |

A file over 64 MiB of random payload, which a checkpoint had reached, grew from 106 to 179 MB
when it was rewritten. So such a file is left as it is.

### Bytes and files, one root against eight (section 1 again)

| Rows from each of 8 | One root, before | One root, after | Eight roots, before | Eight roots, after | One / eight, before | After |
| --- | --- | --- | --- | --- | --- | --- |
| 1,000 | 1, 1,060,864 | 1, 1,060,864 | 8, 8,486,912 | 8, 8,486,912 | 0.12 | 0.12 |
| 10,000 | 1, 1,323,008 | 1, 1,060,864 | 8, 8,486,912 | 8, 8,486,912 | 0.16 | 0.12 |
| 50,000 | 1, 3,682,304 | 1, 1,847,296 | 8, 8,486,912 | 8, 8,486,912 | 0.43 | 0.22 |
| 100,000 | 1, 6,565,888 | 2, 3,694,592 | 8, 8,486,912 | 8, 8,486,912 | 0.77 | 0.44 |
| 200,000 | 2, 14,442,496 | 4, 7,389,184 | 8, 10,584,064 | 8, 10,584,064 | **1.36** | **0.70** |
| 400,000 | 3, 28,086,272 | 8, 14,516,224 | 8, 16,875,520 | 8, 14,778,368 | **1.66** | **0.98** |

- One writer no longer pushes more bytes. Without the fixed 1,060,864 bytes of each file, the
  last row is 6.0 MB against 6.3 MB, or 0.96.
- Files are fewer than from eight roots, or as many, but more than before: the log now counts in
  full against `file_max_size`, so a file closes at about 400,000 small rows and not 1.5 million.

### What it costs

| | Before | After |
| --- | --- | --- |
| Rows/s, 8 senders, 1.6 million rows, 3 runs | 242,000 to 260,000 | 247,000 to 266,000 |
| Rows/s, the writer alone, 3 runs | 259,000 to 273,000 | 274,000 to 282,000 |
| Writer's peak RSS, those runs with 8 senders, MiB | 115 to 116 | 164 to 172 |
| Peak RSS, 8 senders, 150 MiB in 64 KiB payloads, push of 1.5 s | 297 | 372 |
| Peak RSS, the same in 2 KiB payloads | 197 | 278 |
| End with a nearly full file, idle senders, no final push, s (10) | 0.202 (0.173 to 0.247) | 0.220 (0.209 to 0.279) |
| The same with the final push, s (10) | 0.244 (0.216 to 0.288) | 0.257 (0.222 to 0.294) |
| The same beside 8 senders at full speed, s (10) | 1.045 (0.902 to 1.344) | 1.232 (0.908 to 1.539) |
| How often the 2 s limit struck in those 30 ends | 0 | 0 |
| Killed with a nearly full file: next writer's first row stored, s (5) | 0.48 to 0.60 | 0.45 to 0.55 |
| 1,000 keyed rows/s to 100 slots for 60 s: bytes on disk while open | 3,987,669 | 4,066,782 |

- "Nearly full" is 1.48 million rows before, and 368,000 after. The end with no sender busy and no
  push is close to the time of the close alone.
- A close that `shutdown_timeout` cut short (limits of 0.06 to 0.3 s, 12 runs): the next writer
  delivered all 368,100 rows each time. In 10 the rewrite was lost and the file stayed mixed; once
  it was cut after the commit, and the recovered file was sorted; once the close was done in time.
- Changes of writer (section 4 again), 60 with the new wheel in one series: no row lost, and
  received = stored = accepted in each row. Two more series of 20 changes at full speed with each
  wheel, side by side: none lost either. There a writer's end took 0.43 to 0.95 s before and 0.61
  to 1.41 s after with the receiver up. At full speed the wait until "all store again" is noisy
  with both wheels (once 47 s before, once 57 s after), because it needs every queue to be younger
  than 0.5 s at one moment.
- A keyed table's log used to be cleared by a checkpoint at 16 MiB. Now it counts until the file
  closes: 4 MB a minute at 1,000 rows/s, so above about 1,250 rows/s a file can fill in less than 5
  minutes. Batches at full speed write much less log for each row (2 MB for 1,000,000 rows).

## 12. The committed trial: only a file that several runs share keeps its log

Taken on 2026-12-27 in the evening, on the same machine, idle unless it says "busy". Section 11
describes the first version, which raised `checkpoint_threshold` to 64 MiB for every file. Now a
file is opened with DuckDB's 16 MiB, and the threshold is raised once rows of a second run are in
it (and no checkpoint has reached it). So a run alone on a root is as in sections 1 to 9 again.
"Before" is the wheel of sections 1 to 9, "first" that of section 11, "now" the final one.
The "before" and "first" columns of the first table are from the second set of runs.

### One run alone: nothing to sort, and nothing to pay

| One process, default limits | Before: files, bytes | First | Now |
| --- | --- | --- | --- |
| 800,000 small rows | 1, 2,895,872 | 2, 3,694,592 | 1, 2,895,872 |
| 1,600,000 | 1, 5,517,312 | 4, 7,127,040 | 1, 4,468,736 |
| 3,200,000 | 1, 8,925,184 | 8, 14,516,224 | 1, 8,400,896 |
| 750,000 keyed rows to 5,000 slots, 5,000/s | 1, 1,847,296 | 3, 5,017,600 | 1, 1,847,296 |
| 3,000,000 keyed rows to 1,000 slots, 10,000/s, 300 s | 1, 1,847,296 | 5, 7,663,616 | 2, 3,956,736 |

The last row has two files now because its 300 seconds are about one file age, which varies by
20% each way.

A keyed table that two runs share still pays: 1,500,000 rows to 1,000 slots at 10,000/s in all
gave 1 file of 1,585,152 bytes before and 3 files of 4,231,168 now.

### Bytes, one root against eight

| Rows from each of 8 | One root, now | Eight roots, now | One / eight |
| --- | --- | --- | --- |
| 1,000 | 1, 1,060,864 | 8, 8,486,912 | 0.12 |
| 10,000 | 1, 1,060,864 | 8, 8,486,912 | 0.12 |
| 50,000 | 1, 1,847,296 | 8, 8,486,912 | 0.22 |
| 100,000 | 2, 3,694,592 | 8, 8,486,912 | 0.44 |
| 200,000 | 4, 7,389,184 | 8, 10,584,064 | 0.70 |
| 400,000 | 8, 14,516,224 | 8, 16,875,520 | 0.86 |

- The last row again, with every row checked: 6 times idle 0.86 to 0.88 (0.72 to 0.75 without each
  file's fixed 1,060,864 bytes), and 4 times beside 6 busy loops 0.98 (0.97). One root pushed
  14,516,224 to 16,613,376 bytes, eight always 16,875,520. How evenly the processes run decides how
  well the observed times compress, and files grow in steps of 262,144 bytes.
- With the first version a second set of runs gave 1.07 to 1.12 (1.15 to 1.29) on a busy machine, against
  0.98 (0.96) here on an idle one: eight roots pushed only 14.8 to 15.6 MB then, because their files
  were cut at 400,000 rows too.
- The done check's workload at sign-off scale, 9 x 100,000 mixed rows (with the trial;
  that row of section 1 is the client as it is, and its other rows were not measured with the trial): one root 2 files,
  5,267,456 bytes, 223 transactions (before: 1, 6,828,032, 221); nine roots 9 files, 14,266,368 bytes,
  900 transactions. Ratios 4.5, 2.7 and 4.0.

### Equally busy runs, with other numbers of them and of rows

The table above has one number of runs and stops at 400,000 rows from each.
Here K senders each fill N small rows as fast as they can on one root, beside a writer that writes
nothing, and then K runs do so on K roots. Default limits, every file checked, idle machine. "Before"
ran once, "now" twice. Every row was received.

| K | N | Wheel | One root: files, bytes | K roots: files, bytes | One / K |
| --- | --- | --- | --- | --- | --- |
| 2 | 400,000 | before | 1, 6,565,888 | 2, 3,694,592 | 1.78 |
| 2 | 400,000 | now | 2, 3,170,304 | 2, 3,694,592 | 0.86 |
| 2 | 1,600,000 | before | 3, 30,445,568 | 2, 8,937,472 | 3.41 |
| 2 | 1,600,000 | now | 8, 12,681,216 | 2, 8,937,472 to 9,199,616 | 1.38 to 1.42 |
| 2 | 3,200,000 | before | 5, 60,354,560 | 2, 15,753,216 | 3.83 |
| 2 | 3,200,000 | now | 16, 25,100,288 | 2, 15,491,072 to 16,015,360 | 1.57 to 1.62 |
| 4 | 400,000 | before | 2, 16,277,504 | 4, 8,437,760 | 1.93 |
| 4 | 400,000 | now | 4, 7,127,040 | 4, 8,437,760 | 0.84 |
| 4 | 800,000 | before | 3, 30,969,856 | 4, 11,583,488 | 2.67 |
| 4 | 800,000 | now | 8, 14,516,224 | 4, 11,583,488 | 1.25 |
| 8 | 400,000 | before | 3, 28,086,272 | 8, 16,875,520 | 1.66 |
| 8 | 400,000 | now | 8, 14,516,224 | 8, 16,875,520 | 0.86 |
| 8 | 1,600,000 | before | 9, 110,211,072 | 8, 52,527,104 | 2.10 |
| 8 | 1,600,000 | now | 31, 57,266,176 | 8, 50,692,096 to 51,478,528 | 1.11 to 1.13 |

So what decides is the rows from each run, more than the number of runs. A shared file closes at
about 400,000 small rows and is 1.6 to 1.8 MB, of which 1,060,864 bytes are fixed. A run alone put
3.2 million rows in one file of about 8 MB. The more rows each run writes in one file age, the more
of those fixed parts the one writer pays that a writer for each run does not. The second set of runs
gave, for three of these shapes, the same ratios (1.38 and 1.42, 1.25, 1.09).

### One busy run beside one that writes little

One row of a second run makes a file a shared one, so this shape pays in full
and gains nothing. Node A fills 3,200,000 small rows as fast as it can while node B writes at a fixed
rate, default limits, every file checked, idle machine, 3 runs of each. No row was lost.

| B's rate | Wheel | One root: files, bytes | Two roots: files, bytes |
| --- | --- | --- | --- |
| 3 rows/s | before | 1, 7,876,608 to 8,138,752 | 2, 8,937,472 to 9,199,616 |
| 3 rows/s | now | 8, 12,681,216 | 2, 8,937,472 to 9,461,760 |
| 20 rows/s | before | 2, 12,083,200 | 2, 8,937,472 |
| 20 rows/s | now | 8, 12,681,216 | 2, 8,675,328 to 8,937,472 |
| 3 rows/s, A 9,600,000 rows, 1 run | before | 3, 23,367,680 | 4, 25,214,976 |
| 3 rows/s, A 9,600,000 rows, 1 run | now | 24, 37,519,360 | 4, 24,428,544 |

8 x 1,060,864 = 8,486,912 of the 12,681,216 bytes are the fixed bytes of the eight files.

### What it costs

| | Before | Now |
| --- | --- | --- |
| Rows/s, 8 senders, 1.6 million rows, 3 runs | 248,000 to 267,000 | 244,000 to 256,000 |
| Rows/s, the writer alone, 3 runs | 251,000 to 280,000 | 279,000 to 281,000 |
| Writer's peak RSS with 8 senders, MiB | 115 | 172 to 173 |
| Writer's peak RSS alone, MiB | 106 | 118 |
| End, nearly full file, idle senders, no final push, s (10) | 0.207 (0.182 to 0.256) | 0.249 (0.216 to 0.277) |
| The same with the final push, s (10) | 0.228 (0.206 to 0.270) | 0.241 (0.216 to 0.356) |
| The same beside 8 senders at full speed, s (10) | 1.023 (0.661 to 1.268) | 1.130 (0.872 to 1.339) |
| How often the 2 s limit struck in those 30 ends | 0 | 0 |

On a busy machine the margin is gone, with the change and without it. Ends beside 8 senders at full
speed that reached the limit: before 3 of 5, 2 of 6 and 0 of 6; after 5 of 5, 3 of 6 (both the first
version, beside a compiler) and 1 of 6 (now, beside 6 busy loops; median 1.742 s, before 1.412).
With idle senders none of 68 did. Senders at full speed that end with the writer can lose rows of
their own queue at their own limit, with or without the change (0 to 112,371 in a series).

### Mutation testing of the change

`just mutants` on `Store::write`, `is_sortable`, `Store::sort` and `sort_by_run`: 12 mutants tested in
19 minutes, 12 caught.

### When sorting makes a file larger

If the runs write the same long values at the same time, equal values lie together in the mixed
file and apart in the sorted one: 140,000 rows of two runs with equal texts of 100 bytes closed at
6,303,744 bytes mixed and 8,138,752 sorted.

## 13. After the trial: what was kept, and two other ways measured by hand

**The client is the one of sections 1 to 10**: a file closes after 5 minutes or at
25 MiB, with its rows in the order they were stored. The trial was taken out because it trades
requests for bytes (a shared file closed at about 400,000 small rows), made one busy run beside
a slow one worse in both, and gained nothing for rows whose payload outweighs their headers
(the last table of this section). The choice is the maintainer's.

Measured by hand with Python `duckdb` 2.0.1, one thread and a 128 MiB memory limit, on the
mixed file of section 11 (1,568,768 small rows of 8 runs, 13,119,488 bytes), on an idle
four-CPU x86_64 Linux virtual machine. Each figure is from one run.

**Writing the file again into a fresh file** (`ATTACH`, `COPY FROM DATABASE ... (SCHEMA)`, one
`INSERT ... SELECT` for each table, `DETACH`), which would keep the number of files and what
`file_max_size` means:

| How the rows are written | Time | Bytes |
| --- | --- | --- |
| As they lie (no sorting) | 0.49 s | 10,760,192 |
| One `INSERT` for each run (no sort, the run's order is kept) | 0.72 s | 4,993,024 |
| `ORDER BY` run and position | 0.90 s | 4,468,736 |

A file of 100 KB payloads could not be written again at all under the 128 MiB limit (out of
memory). The store forbids access to other files (`enable_external_access(false)`), which a
second file would need. Not built.

**Other block sizes** (DuckDB's default is 256 KiB; the file is made with `BLOCK_SIZE`):

| File | 256 KiB | 128 KiB | 64 KiB | 32 KiB | 16 KiB |
| --- | --- | --- | --- | --- | --- |
| The headers and 1,000 small rows | 1,060,864 | 536,576 | 274,432 | 143,360 | 94,208 |
| 100,000 small rows | 1,585,152 | 929,792 | 733,184 | 2,600,960 | 2,551,808 |
| 1,568,768 small rows, mixed | 10,760,192 | 9,318,400 | 9,187,328 | 38,744,064 | 38,760,448 |
| The same, sorted | 4,468,736 | 3,682,304 | 3,485,696 | 38,514,688 | 38,547,456 |
| 60,000 rows with 1 KB payloads | 60,829,696 | 60,698,624 | 61,616,128 | 63,090,688 | 63,254,528 |
| Time to write those 60,000 rows | 0.95 s | 1.44 s | 2.34 s | 4.07 s | 7.55 s |

So a block of 128 or 64 KiB would halve or quarter the smallest file, which is most of what a
quiet application pushes, and a block of 32 KiB or less makes a file of small rows 3.6 times as
large. Large payloads are written more slowly with smaller blocks. The plan leaves the block
size to the build (`.scratch/client-mvp/CONTEXT.md`); the build kept the default. Not built,
and the writer's throughput and memory with another block size were not measured.

**Rows with a payload, mixed and in run order.** The first trial's two sizes were not kept, so this
was measured again, once, by hand with Python `duckdb` 2.0.1: 60,000 rows of 8 runs with the
client's header columns, a number and 1,024 bytes each, stored in batches of 4,096. Mixed means
pieces of 1 to 64 rows from one run after another, and sorted means by run and position.

| Payload | Mixed | Sorted |
| --- | --- | --- |
| Random bytes | 63,975,424 | 63,975,424 |
| One of 500 repetitive texts | 1,060,864 | 1,323,008 |

So such rows lose nothing by lying mixed. The second file is almost all fixed bytes, and says
only that a payload that DuckDB compresses away does not change this.

## 14. The proof at the end of the build

Run on 2026-12-28, on the same machine, on commit `7b9fd16` with the last review's fixes on top. No
code of the client changed between these runs and the end of that work.

**The done check at sign-off size**, which decision 0013 asks for once: `just py-test --sign-off`, with
the dev build. Its last line was `279 passed in 789.67s (0:13:09)`. The check compares every row; a
plugin beside it wrote down the totals that it compared. "Received" is the rows in the files that
the test receiver stored.

| Case | Written | Received | Counted as refused or lost | Answers |
| --- | --- | --- | --- | --- |
| 1 No loss | 600,003 series, 299,997 keyed | 600,003 and 189 | 0 | 1 x 201 |
| 2 Burst | 900,000 | 146,058 | 753,942 queue full | 1 x 201 |
| 2 Burst into a limit of 1 microsecond | 900,002 | 94,228 | 825,634: 677,747 queue full, 147,887 shutdown | 2 x 201 |
| 3 Killed task, the 8 others | 750,000 | 750,000 | 0 | 1 x 201 |
| 3 The killed one | at most 62,000 | 17,455 | nobody counts; it had seen 5,288 stored | |
| 4 Down, slow, a lost confirmation | 900,000 | 900,000 | 0 | 9 x 201, 1 x 200 |
| 4 A block ends within its limit, down | 900 | 900 | 0 | 1 x 201 |
| 4 The same, slow | 900 | 900 | 0 | 1 x 201, 1 x 200 |
| 4 A refused file of the writer's own | 900,000 | 793,504 | 106,496 after store | 8 x 201, 1 x 422 |
| 4 A refused file that was left behind | 299,997 | 189,405 | 110,592 swept | 2 x 201, 1 x 422 |
| 4 Always 413, then taken | 1,199,997 | 1,199,997 | 0 | 7 x 413, 12 x 201 |
| 5 The limit of a writer | 900,000 | 372,192 | 527,808 after store | 4 x 201 |
| 5 The limit of a root | 299,997 | 193,789 | 106,208 swept | 2 x 201 |
| 5 A push holds its file | 900,000 | 475,734 | 424,266 after store | 5 x 201 |
| 6 A writer that ends while tasks run | 581,200 series, 290,600 keyed | 581,200 and 504 | 0 | 5 x 201 |
| 7 A killed writer, the 8 tasks | 849,800 | 842,746 | 7,054 store failed | 3 x 201 |
| 7 The killed writer | at most 5,000 | 4,000 | nobody counts; it had seen 4,000 stored | |

For the series tables, received and counted add up to written, but for the killed processes and the burst into
1 microsecond. There 19,860 rows arrived that their runs had counted as lost: too high, never too
low. A keyed table keeps one row for each slot in a file, so few of its rows arrive. All of them were
stored.

**The real receiver**, `transect-firth` at `a2c2eb5`, with the release wheel: a parent and six tasks
on one root, with files of 2 seconds. A proxy dropped the first confirmation. The parent ended its block
while the tasks wrote on, one of them became the writer and was killed with `SIGKILL`, and another took
over and recovered its files.

- 8 files were stored, from 9 requests: 8 x 201, and 200 for the one repeat.
- 162,000 rows were written, 158,691 stored and received, and 3,309 counted as `lost_store_failed`. The
  rows that did not arrive are exactly as many as were counted. None came twice.
