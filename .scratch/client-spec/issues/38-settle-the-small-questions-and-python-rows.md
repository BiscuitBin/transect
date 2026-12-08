# 38: Settle the small questions and the Python rows

**Status:** handed back on 2026-12-08 (UTC): the maintainer's answers recorded and carried into the specification, reviewed in two rounds, no code; pushed and opened as a pull request at the maintainer's request. Open question 21 stays open for tickets 39 and 40, by the answer "Encoded size, later"

**Blocked by:** none. It can run alongside tickets 34 to 37, and finishes before ticket 39 edits the specification.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), medium effort. It needs `AskUserQuestion`.

**What to build:** The maintainer settles the remaining questions about tables, tenants and writes that the MVP cannot be built without, and accepts today's behaviour for the rest. The specification carries the answers.

**Questions it owns, to decide:**

- Open question 2: which tenant identifiers are accepted, whether an empty one counts as no tenant, and first, whether the MVP has a single tenant or an ordered key path.
- Open question 3: keyed writes and a full queue.
- Open question 16: default queue capacity and maximum row size, how a table gets its own, and what refuses a bad value.
- Open question 21: how a row's size is measured.
- Open question 24: which counter counts a write to another confluence's table.
- Open question 30: which counter counts a write after the data writer has died, and what becomes of the rows already queued.
- Open question 32: whether the Python client attaches a `NullHandler` to its logger. Its "Until decided" text states no behaviour, so there is nothing to accept.
- Open question 37: how Python raises for a write through a closed handle, whether that write is counted, and what Rust does.
- With no number today: which table kinds and which hosts the MVP supports; the Python row shape; and which values fit each column type.

**Questions it owns, to accept for now:** 9, 22, 23, 27, 28, 29, 33, 34 and 36 keep their "Until decided" behaviour for the MVP. Questions 4, 5, 13 and 31 wait until after it. Put these as short groups to accept, not as reopened questions. If the maintainer wants to change one, put that one alone. Open question 35 is not in either group: ticket 39 puts it, with how a task gets its location.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets", for the maintainer's answers and how questions are put.
- `research/30-an-ordered-key-path-in-place-of-a-single-tenant.md`, "What would change here" and "What the findings bear on".
- `.scratch/prototype-confluence/README.md`, and the strawman index, D7 and the column mapping in `transectpy_sketch.py`. They are guesses to react to, not answers.
- Ticket 20's answers on open questions 24 and 30, and ticket 26's on open question 37.
- `research/14-a-library-logging-its-own-failures.md`, for the questions about logs and counters.

**What to put to the maintainer, in this order:**

1. **What the MVP supports.** Time series tables only, or keyed state too. Python hosts only, or Rust hosts as well. If keyed state is left out, open question 3 waits until after the MVP. If Rust hosts are in, open question 31 and the Rust halves of 27 and 37 must be decided here. Either way decision 0003 stands: the binding reaches the core through the Rust client crate. "Python hosts only" means the MVP supports no Rust host through that crate yet.
2. **Tenants.** A single tenant, or a key path. A key path changes the row, the storage and the hand-over. If it is chosen, put the follow-on choices in items 1 to 5 of research 30's "What would change here", and do not hand back until they are answered. Item 6, the hand-over and its names, goes to ticket 40: list what it must carry in the hand-back. Item 7, projection and access control, is outside the client.
3. **Limits and counters.** Open questions 3 (if it still applies), 16, 21, 24 and 30. Tickets 39 and 40 choose the layout, the engine and the hand-over's format after this ticket. Put open question 21 with at least one measure that names none of them, and say which choices here would wait on them.
4. **Python rows.**
   - The row shape. On 2026-12-01 the maintainer's direction was that the client should not raise for a missing or unknown field, and that typed dictionaries might fit. For each shape, say how a write names its table.
   - Whether the sketch's `Config`, `establish(reporter)` and `get_client` are the basis for the MVP's Python API. What the production reporter is given, such as a location or the receiver's address, follows tickets 39 and 40 and is not asked here.
   - Open questions 32 and 37.
5. **Values.** For each column type: the integer range, whether a Python `bool` or `int` fits a wider column, NaN and infinity, text that is not valid Unicode, naive and non-UTC datetimes, and what counts as JSON. "Nothing is converted" is settled. These say what it means.
6. **Accept for now.** The two groups above.

**What the specification must hold afterwards:** rules for the decided outcomes and counters, the meaning of `fits` and `size_of`, and a note in each accepted question that the maintainer accepts its behaviour for the MVP or has deferred it. The specification covers both languages, so the Python row shape is recorded in this ticket's hand-back for ticket 42.

**Out of scope:** the process model, shutdown and storage (ticket 39); names, reserved words and the hand-over (ticket 40); how third-party libraries reach a confluence (ticket 32's proposal, after the MVP); writing the API or its stub.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back. Request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. Does every write have exactly one outcome and one counter, including after the data writer dies and to another confluence's table?
2. Could two developers build `fits` and `size_of` from the text and disagree about any value?
3. Does an accepted behaviour contradict a settled answer, or fail the first application?
4. Was anything recorded as accepted that the maintainer was not asked about?

**Acceptance criteria:**

- [x] Every question to decide is answered by the maintainer, verbatim in the hand-back, or deferred by their answer about what the MVP supports
- [x] The maintainer has accepted or deferred each question in the second list, and the question says so
- [ ] The rules model the answers to 16, 21, 24, 30 and 37, and to 2 and 3 where they change a rule, and `StandardFacade` states the answer to 32
- [x] The hand-back states the Python row shape and the value rules for every column type
- [x] The glossary, the count of open questions and every comment that cites a removed question are updated
- [x] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [x] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] No code and no dependency is added

## Hand-back

### The questions and the maintainer's answers, verbatim

All were answered on 2026-12-07, local time. "(Recommended)" is part of the label the maintainer was shown. "(notes only)" means no option was selected. The first dialog and "Mac network" are about how tickets 34 to 38 were run.

#### Dialog answered 2026-12-08 03:37 UTC

**Timings.** Where should the timings for tickets 34 to 37 come from? I probed a remote agy session: it is x86_64 Linux with 2 CPUs and 8 GB. The tickets require arm64 macOS and arm64 Linux in Docker, both on your Mac (18 CPUs), and they list x86_64 Linux as not measured.

- Answer: "Build in cloud, time on Mac (Recommended)"
- The option's description: Four cloud agents write and debug the measurement code in parallel. I bring the code back and run the official timings here, one ticket at a time. The tickets' criteria can still be met. Your Mac is busy for a few hours.
- Its preview:

  ```text
  Cloud (parallel)   code, smoke runs on x86_64
          |
  Your Mac (serial)  macOS arm64 + Docker arm64,
                     under the timing lock
          |
  Research files     the two columns the tickets ask for

  STORAGE-MEASUREMENTS.md: unchanged
  ```

**DuckDB.** Which DuckDB version does your application use? Ticket 34 loads that version's Python wheel beside the DuckDB bundled in our module, and cannot start that test without it.

- Answer: "duckdb 1.2.2 (the python package, via pypi)."

**Ticket 38.** Ticket 38 is mostly decisions only you can make (tenants, queue limits, Python row shape, value rules). How do you want to answer them if a remote session works the ticket?

- Answer: "Remote drafts, I ask here (Recommended)"
- The option's description: The remote session reads the research and drafts each question, with options and a recommendation. I check them and put them to you here as dialogs, then pass your exact answers back for it to edit the specification.

**Permissions.** What may the five remote sessions do outside their own machines? They run in turbo mode with no approval prompts, and BiscuitBin/transect is a public repository.

- Answer: "Network and ticket branches"
- The option's description: As above, and each session may also push its research file or specification edits to its own branch. Measurement code is never pushed, and no pull requests are opened. This needs GitHub write access in the remote sessions.


#### Dialog answered 2026-12-08 04:08 UTC

**Table kinds.** Which kinds of table should the MVP support? Time series tables keep every row. Keyed state tables keep only the latest value for each key. You said on 2026-12-07 that state tables should not track a task's status across the parent and its tasks, but not whether keyed state is in the MVP at all. Including it means also building keys, replaced values, their purge rule and the latest-value hand-over.

- Answer: "Time series and keyed state"
- The option's description: Both kinds are built. I then ask open question 3, on what happens when keyed writes meet a full queue. The cost is more rules for the MVP, the hand-over and the test receiver.
- Its preview:

  ```text
  Open question 3 is asked in a later dialog.

  The MVP also builds:
  - keys and replaced values
  - the purge rule for keyed values
  - the latest-value hand-over
  ```

**Hosts.** Which host languages should the MVP support? Your first application is Python. The Rust client crate is built either way, because the Python binding reaches the core through it (decision 0003). The question is whether a Rust application may rely on that crate in the MVP.

- Answer: "Python hosts only (Recommended)"
- The option's description: The Rust crate serves the binding and supports no Rust application yet, so its API can still change. The Rust logging crate and the Rust rules for handles wait until after the MVP.
- Its preview:

  ```text
  open question "31. Which Rust crate is 'the language's
  standard logging facade' in StandardFacade? ... Until
  decided, StandardFacade names no Rust crate. Deferred
  until after the MVP by the maintainer's answer of
  2026-12-07 (ticket 38): the MVP supports Python hosts
  only; the Rust client crate serves the binding (decision
  0003) and supports no Rust host yet."
  ```

**Tenant shape.** Should a row's tenant stay one optional identifier, or become an ordered key path, such as an organisation and then an environment? You raised the key path on 2026-12-02. The research found no system whose stated reasons justify either choice for this client.

- Answer: "Ordered key path"
- The option's description: The row, the storage and the hand-over carry ordered levels. Up to seven follow-on questions come next, and every tenant rule changes before the MVP can be planned.
- Its preview:

  ```text
  A row carries, for example:
    [("org", "acme"), ("env", "prod")]

  Asked next: path shape, how tables declare levels, empty
  and partial paths, overrides, counters, keyed slots, and
  accepted values. Ticket 40 carries the levels into the
  hand-over.
  ```

**Mac network.** May I use the network on this Mac for tickets 34 to 38? Your earlier answer covered only the remote sessions. The local timings need crates, wheels and the python:3.11-bookworm image, and each new ticket worktree needs `just initialize` before the full gate can run.

- Answer: "Yes, for both (Recommended)"
- The option's description: I download what the measurements need and run `just initialize` in the new ticket worktrees. This approves no pushes or pull requests from this Mac.
- Its preview:

  ```text
  Allowed on this Mac, tickets 34 to 38:
  - crates, wheels, the Rust toolchain and the
    python:3.11-bookworm image
  - just initialize, in each new ticket worktree

  Not covered: pushes, pull requests, posting
  ```


#### Dialog answered 2026-12-08 04:19 UTC

**Path shape.** You chose an ordered key path for tenants. When code gives a path, does it name each level, or give only the values in order? A path is given when a client handle is opened, or on a single write. All names in the previews are placeholders.

- Answer: "Named, ordered levels (Recommended)"
- Notes: "For languages that have the option could we use an ordered map (e.g. python's dict)?"
- The option's description: Each value says which level it is, so a swapped pair can be noticed, and key=value folders downstream have the names they need. The cost is repeating the names wherever a path is given.
- Its preview:

  ```text
  A path is an ordered list of (level name, value) pairs.

    tenant = [("org", "acme"), ("env", "prod")]

  Downstream it could become:
    org=acme/env=prod/
  ```

**Table levels.** Does a tenant-scoped table declare which levels it expects, or accept any path? Today a table declares only whether it is tenant-scoped or tenant-free. This decides whether the client can tell a full path from a partial or wrong one.

- Answer: "Tables declare levels (Recommended)"
- Notes: "I'm not completely understand the repeated case, why not repeated?"
- The option's description: A scoped table lists its levels in order, and all are required. Every attributed row then has the same levels, and mismatches can be counted. If one handle writes to tables with different levels, a rule must say what happens, and I ask that next.
- Its preview:

  ```text
  jobs  = table(..., tenant_levels=["org", "env"])
  users = table(..., tenant_levels=["org"])

  A declaration is refused, loudly, if a level name is
  empty, repeated, or the same as one of its column names.
  An identical redeclaration has the same levels in the
  same order.
  ```


#### Dialog answered 2026-12-08 04:34 UTC

**Extra levels.** What happens when a path has levels the table doesn't declare? For example, a handle opened with org and env writes to a `users` table that declares only org. This will be common if one handle writes to several tables.

- Answer: "Use the declared ones (Recommended)"
- The option's description: The table takes the levels it declares, and one handle works for every table. This matches today's rule for tenant-free tables: a handle's extra is ignored, and an extra named on the write itself is dropped, counted and logged.
- Its preview:

  ```text
  handle: {"org": "acme", "env": "prod"}

  jobs  (org, env)   stores org=acme, env=prod
  users (org)        stores org=acme
  logs  (no tenant)  stores nothing

  Not counted: an extra level from the handle
  Counted as tenant_dropped and logged: an extra level
  named on the write itself

  The table's order is stored, whatever the dict's order.
  ```

**Missing level.** What happens when a path is missing a level the table declares? For example, only org is given and the table declares org and env. Today a scoped row with no tenant is kept, marked unattributed, counted, and never given to any tenant.

- Answer: "Keep as unattributed (Recommended)"
- The option's description: The row is kept and counted, and is never given to a broader scope than intended. An empty path is treated the same way. The cost is that the levels that were given are not stored.
- Its preview:

  ```text
  jobs declares (org, env)
  write with {"org": "acme"}

  Row:     kept, unattributed, no levels stored
  Counted: accepted, and unattributed
  ```

**Override.** When a handle has a path and a single write also names one, how do they combine? Today a write's tenant replaces the handle's.

- Answer: "Write replaces the path (Recommended)"
- The option's description: Today's rule. What you see on the write is all that applies, so levels from two sources never mix by accident. The cost is repeating the outer levels when only one changes.
- Its preview:

  ```text
  handle: {"org": "acme", "env": "prod"}
  write:  {"env": "test"}

  Path used: {"env": "test"}
  For jobs (org, env), org is now missing.
  ```

**Level values.** Which values may a level have, and does an empty one count as missing? Today any string is a tenant, even an empty one. Writes never fail, so a value that isn't accepted must still end in a counted outcome.

- Answer: "Any text; empty is missing (Recommended)"
- The option's description: Any non-empty text is accepted and compared exactly. A blank value, such as an unset variable, counts as a missing level instead of becoming a tenant named "".
- Its preview:

  ```text
  "acme"   accepted
  "Acme"   accepted, and different from "acme"
  " acme"  accepted: nothing is trimmed
  ""       the level is missing
  42       not text: if the table would use it, the write
           is refused and counted as rejected_invalid
  ```


#### Dialog answered 2026-12-08 05:07 UTC

**Same entry.** In a keyed state table, when do two rows count as the same entry, so that the newer replaces the older? Today it is when the tenant and the key are both equal. With key paths, the tenant part needs a rule.

- Answer: "Equal path and key (Recommended)"
- The option's description: Every declared level and the key must be equal. Every attributed row in a table has the same levels, so no partial match is possible. Unattributed rows form a group of their own, as today.
- Its preview:

  ```text
  settings declares (org, env), key = name

  org=acme env=prod  name=theme   entry 1
  org=acme env=test  name=theme   entry 2
  unattributed       name=theme   entry 3

  A newer row replaces an older one only within the
  same entry.
  ```

**Row size.** How is a row's size measured against its table's maximum row size? A row over the maximum is refused and counted, but the limit has no unit yet. The storage engine and the hand-over's format are chosen later, in tickets 39 and 40.

- Answer: "Encoded size, later"
- The option's description: Measures the row as it is stored or sent, so it is closer to real bytes. It has to wait for tickets 39 and 40, and encoding a row just to measure it adds work to every write.
- Its preview:

  ```text
  The maximum row size has no unit until tickets 39 and 40
  choose an encoding.
  ```

**Other table.** Which counter counts a write to a table that belongs to a different confluence from its handle's? You settled on 2026-12-01 that the write is discarded and counted on the handle's confluence. Until a counter is chosen, it is the one write with no defined outcome.

- Answer: "New counter (Recommended)"
- The option's description: The handle's confluence gets its own counter for this mistake, so each outcome keeps one clear counter. It is counted but not logged, like the other confluence-wide discards.
- Its preview:

  ```text
  discarded_foreign_table   (new, confluence-wide)

  Checked in this order:
    the handle is closed
    no run is in force
    the run is closing
    the table belongs to another confluence   <- new
    the row does not fit
    ...
  ```

**Dead writer.** If the data writer dies, which counter counts later writes, and what happens to rows already queued? You settled that later writes are discarded at once and counted. Nothing will ever store the queued rows, and you called holding data in memory with no writer "probably unacceptable".

- Answer: "New counter; drop queues (Recommended)"
- The option's description: Each table counts its later writes in a new counter and logs them like other lost data. Queued rows are lost at once and counted as failed stores, which frees their memory.
- Its preview:

  ```text
  The data writer dies:
    rows in hand    lost_store_failed
    rows queued     lost_store_failed, memory freed
    later writes    discarded_writer_stopped (new, per table)

  A later row that does not fit, or is too large, still
  counts as invalid or oversize, so bugs stay visible.
  ```


#### Dialog answered 2026-12-08 05:28 UTC

**Limits.** What is the default queue capacity, can a table set its own limits, and what refuses a bad value? Each table's queue holds rows in memory until they are stored. The sketch used 10,000 rows, about 2 MB per table for 200-byte rows. The maximum row size gets no default yet, because you chose to measure it later. To use another number, type it under Other.

- Answer: "Defaults, config only"
- Notes: "They should not be specified per table. There should be a total max per writer with some fairness in terms of how it is balanced so that one queue can not starve the others."
- The option's description: The same default and the same refusals, but every table shares one setting. Simpler, though one busy table means a longer queue for all of them.
- Its preview:

  ```text
  Config()                        # queue_capacity = 10_000
  Config(queue_capacity=50_000)   # every table

  A declaration carries no limits.
  ```

**Keyed queue.** In a keyed state table, should a newer value replace one still waiting in the queue for the same entry? Today every write takes its own place, so a burst can fill the queue and the newest value is refused while older ones wait.

- Answer: "Every write queued (Recommended)"
- Notes: "this is fine for now if it is more simple. state based should be lower volume."
- The option's description: Keeps today's rule, the same as for time series, with no extra lookup on each write. The cost is that a burst can lose the newest value. That loss is counted and logged.
- Its preview:

  ```text
  queue full, waiting: theme=1, theme=2
  write theme=3

  Result: theme=3 refused, counted as rejected_queue_full
  Stored in the end: theme=2
  ```

**Row shape.** What does a row look like in Python, and how does a write name its table? On 2026-12-01 you said the client should not raise for a missing or unknown field, and that typed dictionaries might fit. The names in the previews are placeholders.

- Answer: "Typed dictionaries (Recommended)"
- Notes: "Maybe the should apply to the row key as well."
- The option's description: Rows are plain dicts that a type checker can check, and nothing raises at run time. The cost is passing the table on every write. How well mypy and pyright handle this signature still has to be tested.
- Its preview:

  ```text
  class RequestLog(TypedDict):
      path: str
      status: int
      ms: NotRequired[float]        # an optional column

  request_log = confluence.time_series(
      RequestLog, namespace="ops", name="request_log",
      tenant_levels=["org"])

  client.write(request_log, {"path": "/a", "status": 200})
  client.write(request_log, {"path": "/a"})
    # type checker: "status" is missing
    # run time: counted as rejected_invalid, no raise
  ```

**NullHandler.** Should the Python client attach a NullHandler to its logger? The client logs lost data as warnings. If an application has set up no logging, Python prints those warnings to standard error. A NullHandler would silence them.

- Answer: "(notes only)"
- Notes: "if this is considered best practice and is standard among our peers."


#### Dialog answered 2026-12-08 05:38 UTC

**Fair sharing.** How should one total queue limit per data writer be shared fairly between tables? You asked for a total, with no table able to starve the others. A write never waits, so when the limit is reached something has to be refused or dropped. I've kept 10,000 rows as the default, now as the total for all tables; type another number under Other.

- Answer: "Drop from the fullest"
- The option's description: Any table can use all the space. When it is full, a write from a smaller queue pushes out a row from the fullest one. It uses the space best, but drops rows already accepted, so it needs a new loss counter.
- Its preview:

  ```text
  Total 10,000 rows, 5 tables

  One busy table can hold all 10,000.
  A quiet table writes: the busy table's oldest queued row
  is dropped, and counted in a new counter, lost_evicted.
  ```

**Typed keys.** You noted that typed dictionaries should maybe "apply to the row key as well". Which key did you mean: the tenant key path (org, env), or the key of a keyed state table?

- Answer: "Both"
- Notes: "as long as it doesn't end up being too much of a pain and detracting from the user experience, as long as it generally adds and improves correctness."
- The option's description: Both the tenant path and the keyed table's key are declared from TypedDicts, with the benefits and costs of each.
- Its preview:

  ```text
  settings = confluence.keyed_state(
      SettingKey, Setting, namespace="ops", name="settings",
      tenant=Scope)

  with confluence.get_client(tenant=path) as client:
      client.write(settings, {"name": "theme"},
                   {"value": "dark"})
  ```

**NullHandler.** You would attach a NullHandler if it is best practice and standard among your peers. The research doesn't show that: Python's guide allows it but does not ask for it, and of the four Python libraries read, only urllib3 adds one. OpenTelemetry adds none. Shall I leave it out?

- Answer: "Leave it out (Recommended)"
- The option's description: An application with no logging set up still sees on standard error that data was lost.
- Its preview:

  ```text
  The client installs no handlers: in Python not even a
  NullHandler, so a host that configures no logging sees
  WARNING records on standard error, as Python's own
  default does.
  ```

**Python API.** Should the sketch's three calls be the basis of the MVP's Python API: a Confluence made from a Config, `establish(reporter)` for a run, and `get_client(...)` for a unit of work? Only these calls would be taken from the sketch. What the production reporter is given waits for tickets 39 and 40.

- Answer: "The three calls (Recommended)"
- The option's description: They match the specification's shape and your earlier decisions on Config and establish. Settings come only from Config, and only the two built-in reporters are accepted.
- Its preview:

  ```text
  confluence = Confluence(Config())
  jobs = confluence.time_series(...)

  def main(reporter) -> None:
      with confluence.establish(reporter):
          with confluence.get_client(tenant=path) as client:
              client.write(jobs, {...})

  main(Production(...))   # in a deployment
  main(Fake())            # in a test
  ```


#### Dialog answered 2026-12-08 05:49 UTC

**Own queue.** The total queue limit is reached, and the table being written to is itself the fullest, or tied for fullest. Which row is lost? You chose that a smaller queue's write pushes out the fullest table's oldest row, which doesn't cover this case. It is the usual case when one busy table floods.

- Answer: "Refuse the new row (Recommended)"
- The option's description: Matches your earlier answer that a full queue refuses the arriving keyed value, and only drops accepted rows when another table needs the room. The cost is that the newest rows of a flood are the ones lost.
- Its preview:

  ```text
  jobs holds 10,000 of 10,000 and writes again

  new row:      refused, rejected_queue_full
  queued rows:  unchanged
  ```

**Closed write.** When Python code writes through a client handle whose block has ended, which exception is raised, and is the write still counted? You already settled that it raises.

- Answer: "Own error, counted (Recommended)"
- The option's description: A dedicated error lets callers catch exactly this mistake, and `except RuntimeError` still works. Counting it keeps the promise that every write is counted once.
- Its preview:

  ```text
  class ClientClosedError(RuntimeError): ...

  with confluence.get_client() as client:
      pass
  client.write(jobs, {...})
    # counted in discarded_client_closed
    # then raises ClientClosedError
  ```

**Values.** Which Python values fit boolean, integer, float, text and bytes columns? You settled that nothing is converted. A value that doesn't fit loses its whole row, which is counted as invalid. The options differ only on floats. Starting strict can be relaxed later without breaking callers.

- Answer: "Exact types, finite floats (Recommended)"
- The option's description: The strictest reading, and it keeps every storage engine and format possible. The cost is that a single NaN, or a whole number such as 3 in a float column, loses its row.
- Its preview:

  ```text
  boolean  True, False             not 0 or 1
  integer  int within 64 bits      not bool, not 3.0
  float    finite float            not NaN, inf, or 3
  text     str valid as UTF-8      not bytes
  bytes    bytes                   not bytearray

  Subclasses such as StrEnum and IntEnum fit.
  None in an optional column is the same as leaving it out.
  None in a required column does not fit.
  ```

**Timestamps.** Which Python datetimes fit a timestamp column? Times are stored as UTC microseconds. A naive datetime, one with no time zone, doesn't say which moment it means.

- Answer: "Any aware datetime (Recommended)"
- The option's description: Any datetime with a time zone fits and is stored as the exact moment it names. The zone itself is not kept. Naive datetimes don't fit.
- Its preview:

  ```text
  12:00+00:00   fits, stored as 12:00 UTC
  14:00+02:00   fits, stored as 12:00 UTC
  12:00 naive   does not fit: rejected_invalid
  date, int     do not fit: rejected_invalid
  ```


#### Dialog answered 2026-12-08 05:54 UTC

**JSON.** What fits a json column: Python values such as dicts and lists, or a string that already holds JSON text? A Python string can't mean both, so one reading has to be chosen.

- Answer: "Python values (Recommended)"
- The option's description: Natural to write, checkable by a type checker, and held to the same rules as your other columns. The nesting limit of 128 is my addition, so that deep or circular values have a clear answer.
- Its preview:

  ```text
  {"a": [1, 2.5, None, "x"]}   fits
  "hello"                      fits, as a JSON string
  None for the whole column    the value is left out

  Do not fit: tuples, sets, bytes, datetimes, NaN, inf,
  ints beyond 64 bits, keys that are not str, circular
  values, and more than 128 levels of nesting.
  ```

**Accept nine.** Do you accept today's behaviour for nine open questions, for the MVP only? Each question stays open for later, with a note that you accepted it. Two have a real cost: 22 means a long-running parent logs a continuing loss once, then its total only at the end; 36 means a conflicting table declared mid-run raises in the application.

- Answer: "Accept all nine (Recommended)"
- The option's description: None of them conflicts with your answers or with your first application as described.
- Its preview:

  ```text
   9  A namespace is only a name.
  22  A loss total is logged only when establish ends;
      unattributed rows and confluence-wide discards are
      counted, not logged.
  23  A fake reporter in a forked child is refused loudly.
  27  One thread or task per handle: documented, not checked.
  28  Table counters start at zero with each run.
  29  Diagnostics describe the most recent run only.
  33  A dropped tenant is logged as a warning.
  34  Only the production and fake reporters exist.
  36  A refused declaration always raises, even mid-run.
  ```

**Defer four.** Do you want to defer four open questions until after the MVP? They concern things the MVP does not build, and each stays open with a note saying so.

- Answer: "Defer all four (Recommended)"
- Notes: "Are you sure that all of these do not concern the mvp, double check with Neon (`agy`)? Should we handle 4 and 5?"
- The option's description: Snapshot tables can't be written yet, the client compares nothing between runs, and the MVP supports no Rust applications.
- Its preview:

  ```text
   4  Does one snapshot capture replace one tenant's rows,
      or every tenant's?
   5  How is a snapshot capture expressed and bounded?
  13  Does a declaration carry a version or a hash?
  31  Which Rust logging crate is used?
  ```


#### Dialog answered 2026-12-08 06:09 UTC

**Snapshots.** Should the MVP handle snapshot tables (open questions 4 and 5)? A snapshot table would replace its whole contents with each capture. Neon's advice is to wait: a large capture doesn't fit the 10,000-row queue, the design depends on tickets 39 and 40, and it can be added later. But today a snapshot table can be declared and never written, which Neon would close off now.

- Answer: "Defer, refuse for now (Recommended)"
- The option's description: Both questions wait, and declaring a snapshot table fails loudly in the MVP. Nobody can declare a table that can never hold data.
- Its preview:

  ```text
  Declaring a snapshot state table is refused, loudly,
  in the MVP.

  open questions 4 and 5: "... Deferred until after the MVP
  by the maintainer (2026-12-07, ticket 38)."
  ```

**Deletes.** Will your first application need to delete entries from keyed state tables, such as a setting or a job that no longer exists? Keyed tables can replace a value but not remove one. Neon could not tell from the files, and snapshots would be one way to do it.

- Answer: "(notes only)"
- Notes: "explicit deletes will not be a thing."

**13 and 31.** Can open questions 13 (a version or hash on each table declaration) and 31 (which Rust logging crate) wait until after the MVP? Neon says yes to both. For 31 it adds a condition: the Rust core should pass its log records straight to Python's logging, not through a Rust logging crate, or the crate has to be chosen now.

- Answer: "Defer both (Recommended)"
- The option's description: Each run already stores its full table definitions, so a version can be added later. Neon's logging condition goes to ticket 42 as a point for the decision record.
- Its preview:

  ```text
  open questions 13 and 31: "... Deferred until after the
  MVP by the maintainer (2026-12-07, ticket 38)."

  For ticket 42: the core hands its log records to the
  Python binding directly, with no Rust logging crate.
  ```


#### Dialog answered 2026-12-08 06:52 UTC

**None level.** A tenant level is given as None, for example `{"org": "acme", "env": os.environ.get("ENV")}` with ENV unset. Is that level missing, or is the row refused? You chose that an empty string counts as missing, so that a blank value such as an unset variable doesn't become a tenant. In Python, an unset variable is usually None.

- Answer: "Missing, like \"\" (Recommended)"
- The option's description: The row is kept as unattributed and counted, the same as for an empty string, so no data is lost. The cost is that the mistake is a little less visible.
- Its preview:

  ```text
  {"org": "acme", "env": None}

  jobs (org, env):  kept, unattributed
  Counted:          accepted, and unattributed
  ```

**Empty path.** A single write passes an empty path, `tenant={}`, through a handle that has a tenant. Does the empty path replace the handle's tenant, or is it ignored? You chose that a write's path replaces the handle's whole path, which the draft applies here too.

- Answer: "It replaces (Recommended)"
- The option's description: One rule with no exception, and it gives a way to write a row with no tenant on purpose. The cost is that an accidentally empty dict makes the row unattributed.
- Its preview:

  ```text
  handle: {"org": "acme"}

  write(users, {...})              org=acme
  write(users, {...}, tenant={})   unattributed
  ```

**T | None.** A row's TypedDict has a field such as `ms: float | None`, without NotRequired. What should declaring that table do? You chose that None does not fit a required column, so a type checker would allow a None that then loses its row.

- Answer: "Refuse it (Recommended)"
- The option's description: Declaring the table fails at start-up and tells the developer to use NotRequired. It can be relaxed later without breaking anyone. This is what the draft says now.
- Its preview:

  ```text
  ms: float | None               # refused at declaration
  ms: NotRequired[float | None]  # an optional column
  ```


After "Path shape" and "Table levels" the agent answered the two notes: a Python `dict` works, with an ordered map or a list of pairs elsewhere, and the table's declared order is the one stored; "repeated" means twice in one table's list, and different tables may share a level name. The "Extra levels" preview then showed the stored order to the maintainer.

After "Defer four" a fenced reviewer on `agy` with Neon (`gemini-4-neon-high`) checked open questions 4, 5, 13 and 31, as the note asked. Its advice is what the dialog with "Snapshots", "Deletes" and "13 and 31" reports.

In the "Limits" dialog, the first option, shown beside the chosen one, was labelled "Defaults, tables override (Recommended)". Its preview included `Config(queue_capacity=0)        # raises ValueError` and `Config(queue_capacity=True)     # raises TypeError`.

### Each change and the answer behind it

| Answer in the answers above / follow-up (2026-12-07) | Spec / handbook change |
| --- | --- |
| **Q1 Table kinds:** `"Time series and keyed state"` | Both kinds stay active in the specification (already modelled). Recorded below for ticket 42. |
| **Q2 Hosts:** `"Python hosts only (Recommended)"` | Specification keeps both host languages in `HostLanguage` (`python \| rust`) because the module covers both languages; MVP host scope is recorded below for ticket 42. Open question `37` keeps its Rust half open. |
| **Q3 Tenant shape:** `"Ordered key path"` + **K1 Path shape:** `"Named, ordered levels"` (Python `dict` / ordered map / list of pairs; stored in table's declared order) | Added `TenantLevel`, `SuppliedLevel`, `SuppliedTenant`, `LevelValueKind`, and black-box `resolve_tenant(levels, bound)`. Replaced `ClientHandle.tenant: String?` with `SuppliedTenant?`, and `Row.tenant` / `RecordedWrite.tenant` with `List<TenantLevel>`. Updated `Includes`, `Vocabulary`, `Attribution`, `HandOver`, `FakeReporterRecords`, `OnlyAttributedRowsCarryATenant`, and `docs/project/glossary.md` (`Tenant`, `Tenant levels`). Removed open question `2`. |
| **K2 Table levels:** `"Tables declare levels"` (ordered list; empty, repeated within one table, or equal to a column name refused loudly; identical redeclaration matches order; different tables may share level names) | Added `TableDefinition.tenant_levels: List<String>`. Updated `DeclareTable` and `DeclaredTablesStateTheirTenantScope` to enforce: `tenant_scope != null`, `tenant_free implies tenant_levels.count = 0`, `tenant_scoped implies tenant_levels.count > 0`, every level name `!= ""`, `tenant_levels.unique.count = tenant_levels.count`, and no level name equal to any column name. Updated `RedeclareIdenticalTable`, `Declaring.RedeclarationReturnsTheSameTable`, `HandOver` (exposes `c.table.definition.tenant_levels`), and open question `20`'s sentence on modelled refusals. |
| **K5 Extra levels:** `"Use the declared ones"` (only declared levels stored, in table's order; extra level on handle not counted; extra level named on write counted in `tenant_dropped` and logged) | Added `Table.tenant_is_complete(bound)` and `Table.write_drops_tenant(write_tenant)` and wired them into `AcceptRow`, `AcceptRowByEvicting`, and `AcceptRowOnFakeReporter`. Updated comments on `TableCounters.tenant_dropped`, `Row.tenant_dropped`, `RecordedWrite.tenant_dropped`, `FailureKind`, `FailureEpisode`, `StandardFacade`, open question `33`, and `docs/project/glossary.md` (`Dropped tenant`). |
| **K3 Missing level:** `"Keep as unattributed"` (missing level or empty path kept as `unattributed`, no levels stored, counted in `accepted` and `unattributed`) | `AcceptRow`, `AcceptRowByEvicting`, and `AcceptRowOnFakeReporter` set `attribution: unattributed`, `tenant: []`, and increment `counters.unattributed` whenever `table.is_tenant_scoped and not table.tenant_is_complete(bound)`. Updated `Attribution`, `OnlyAttributedRowsCarryATenant`, and `docs/project/glossary.md` (`Unattributed`). |
| **K4 Override:** `"Write replaces the path"` (`bound = tenant ?? handle.tenant`) | Kept `let bound = tenant ?? handle.tenant` in `RefuseInvalidRow`, `RefuseOversizeRow`, `DiscardWriteAfterWriterDied`, `RefuseRowWhenQueueFull`, `AcceptRowByEvicting`, `AcceptRow`, and `AcceptRowOnFakeReporter`, updated comments to state whole-path replacement. |
| **K7 Level values:** `"Any text; empty is missing"` (exact, nothing trimmed; `""` means missing; non-text refused as `rejected_invalid` if the table would use it) | Modelled via `LevelValueKind { valid_text \| empty_text \| non_text }` and `Table.tenant_is_invalid(bound)` (checks only levels in `definition.tenant_levels` on tenant-scoped tables). Added `or table.tenant_is_invalid(bound)` to `RefuseInvalidRow`, and `requires: not table.tenant_is_invalid(bound)` to all later write rules. |
| **K6 Same entry:** `"Equal path and key"` (newer replaces older only within the same entry; unattributed rows are a group of their own) | `Row.shares_slot_with(other)` compares `tenant = other.tenant` over `List<TenantLevel>` (equal level names and exact values in declared order) when `attribution = attributed`, and groups `unattributed` rows together. Updated `Vocabulary` and `HandOver.LatestValuePerKey`. |
| **Q5 Row size:** `"Encoded size, later"` | Kept open question `21` open, updated with settled note pointing to tickets 39 and 40. Black-box `size_of(definition, values, bound)` measures the row the write would store, its tenant levels included (Derived). |
| **Q6 Other table:** `"New counter"` (`discarded_foreign_table`, confluence-wide, counted not logged, checked after closing and before invalid) | Added `discarded_foreign_table` to `WriteOutcome`, `Confluence` (initialized to 0 in `CreateConfluence` and `ForkCopiesConfluence`), and `Diagnostics`. Added `DiscardWriteToForeignTable`. Added `requires: table.confluence = confluence` to all later write rules. Widened `surface Writing` to `Tables where confluence.process = app and definition.kind != snapshot_state` (removing unused `Confluence.row_tables`). Updated `FakeReporterRecordsWrite` comment, write-order comment, and `EveryWriteIsCountedOnce`. Removed open question `24`. |
| **Q7 Dead writer:** `"New counter; drop queues"` (`in_hand` and `queued` rows -> `lost_store_failed`, memory freed; later writes -> `discarded_writer_stopped`, per-table, logged like other lost data; invalid and oversize checked first) | Added `discarded_writer_stopped` to `WriteOutcome`, `TableCounters`, `OpenCountersForLateTable`, `AttachRun`, and `RunDiagnostics`. Added `writer_stopped` to `FailureKind`. Added `Run.writer_is_stopped` (used in `writer_has_stopped` too). Added `queued -> lost_store_failed` to `Row.transitions status`. Widened `LoseRowToStoreFailure` to `row.status in {queued, in_hand}` and `DataWriterDiesUnexpectedly` to iterate `writer.run.waiting_rows`. Added `DiscardWriteAfterWriterDied` (after `RefuseOversizeRow`, before queue-full rules), and added `requires: not run.writer_is_stopped` to `RefuseRowWhenQueueFull`, `AcceptRowByEvicting`, and `AcceptRow`. Removed open question `30`. |
| **Q8 Limits:** `"Defaults, config only"` (10,000 total per data writer, config only, no per-table limits) + **Fair sharing:** `"Drop from the fullest"` (`lost_evicted`) + **Own queue:** `"Refuse the new row"` (`rejected_queue_full` when fullest or tied) | Set `config.queue_capacity: Integer = 10_000`; kept `config.max_row_size: Integer` without default. Moved `queue_capacity` and `max_row_size` from `Table` to `Confluence` (set in `CreateConfluence` with `>= 1` guards, which the answer covers for `queue_capacity` and which are Derived for `max_row_size`; copied in `ForkCopiesConfluence`). Added `ConfiguredLimitsArePositive`. Changed `QueueDepthWithinCapacity` to `run.queued_rows.count <= run.confluence.queue_capacity`. Added `Run.queued_now`, `Run.has_room`, `TableCounters.is_fullest`, `TableCounters.lost_evicted`, `TableCounters.evicted_rows`, `Row.status` `lost_evicted` (`queued -> lost_evicted`, terminal), `FailureKind.evicted`, and black-box `row_to_evict`. Updated `RefuseRowWhenQueueFull` (`not run.has_room`, `counters.is_fullest`). Added `AcceptRowByEvicting` (`not run.has_room`, `not counters.is_fullest`), which evicts and accepts in one rule. Updated `EveryLossIsCountedOnce`, `RunDiagnostics`, `Includes`, and `docs/project/glossary.md` (`Local ingest queue`). Narrowed open question `16` to default `max_row_size` only. |
| **Q9 Keyed queue:** `"Every write queued"` | Documented on `RefuseRowWhenQueueFull` and `AcceptRow` that every write (including keyed state writes) takes a place in the shared queue with no coalescing. Removed open question `3`. |
| **Q10 Row shape:** `"Typed dictionaries"` + **Typed keys:** `"Both"` | Recorded below for ticket 42; not modelled as Python syntax in the spec. |
| **Q11 / NullHandler:** `"Leave it out"` | Updated `HostLog.StandardFacade` to state that Python attaches no `NullHandler`, so an unconfigured host sees `WARNING` records on stderr. Removed open question `32`. |
| **Q12 Python API:** `"The three calls"` | Recorded below for ticket 42; not modelled as Python syntax in the spec. |
| **Q13 Closed write:** `"Own error, counted"` (`discarded_client_closed`, then raises `ClientClosedError(RuntimeError)`) | Added `HostLanguage { python \| rust }` and `HostProcess.language`. Split `DiscardWriteThroughClosedHandle` into `DiscardWriteThroughClosedHandleInPython` (counts in `discarded_client_closed`, emits `WriteDecided` if `has_run`, emits `ClientClosedErrorRaised`) and `DiscardWriteThroughClosedHandleInRust` (counts and records without raising until open question `37` is decided). Updated `ClientHandle`, write-order comment, `NeverFailsNeverBlocks`, `EveryWriteIsCountedOnce`, and narrowed open question `37` to the Rust half only. |
| **Q14 Values, Q15 Timestamps, Q16 JSON** | Added language-independent value domains for all 7 `ColumnType`s to the `fits(definition, values)` specification in the header of `docs/specs/transect-client.allium`. Full Python type rules recorded below for ticket 42. |
| **Q17 Accept nine (`9, 22, 23, 27, 28, 29, 33, 34, 36`)** | Appended `The maintainer accepts this behaviour for the MVP (2026-12-07, ticket 38).` to all nine open questions (and updated surface comments referencing `22`, `27`, `29`, `33`, `36`). The preview's line for 23 was shorter than the question: what is accepted is the refusal on an inherited confluence. That a confluence the child creates for itself may be given a fake reporter is not part of question 23; the maintainer confirmed it in ticket 11 (statement 12). |
| **Follow-up (a), OQs 4 and 5:** `"Defer, refuse for now"` | Added `requires: definition.kind != snapshot_state` to `DeclareTable` and added `invariant NoSnapshotStateTablesDeclared`. Updated `TableKind` comment, open question `20`'s modelled-refusals sentence, and `docs/project/glossary.md` (`Snapshot state table`). Added `Until decided, declaring a snapshot state table is refused loudly.` and `Deferred until after the MVP by the maintainer (2026-12-07, ticket 38).` to open questions `4` and `5`. |
| **Follow-up (b), OQs 13 and 31:** `"Defer both"` | Added `Deferred until after the MVP by the maintainer (2026-12-07, ticket 38).` to open questions `13` and `31`, and noted deferral in `Declaring.@guidance` and `HostLog.StandardFacade`. Recorded below for ticket 42 that the core hands its log records to the Python binding directly, with no Rust logging crate. |
| **Follow-up (c), Keyed state deletes:** `"explicit deletes will not be a thing."` | Added `@guarantee KeyedEntriesAreOnlyReplaced` to `surface Writing`, updated `enum TableKind` comment, and updated `docs/project/glossary.md` (`Keyed state table`) to state that application code cannot remove a keyed state entry, only replace it. |
| **Handbook count** | Updated `docs/how-to/work-with-the-specs.md` from `30 open questions` to `27 open questions`: five removed (2, 3, 24, 30, 32) and two added by the review (38, a repeated level name in a list of pairs; 39, a time finer than a microsecond). |


### Every "Derived" statement

#### Marked `"Derived"` in `docs/specs/transect-client.allium`

1. **JSON nesting depth counting** (`fits` black-box comment): a scalar or null has depth 0, an empty array or object has depth 1, and any other array or object is one deeper than its deepest member, so depth `<= 128` fits and depth `>= 129` does not. Only a value that contains itself is circular; one that appears in several places is not, and counts towards the row's size at each.
2. **Tie-breaking among multiple fullest tables on eviction** (`row_to_evict` black-box comment): when several tables other than the writing table are tied for the largest `queued_now`, which tied table loses its oldest queued row is not specified.
3. **Invalid tenant path container shape** (`SuppliedTenant`, `Table.tenant_is_invalid`, `Table.write_drops_tenant`, `RefuseInvalidRow`): `valid_shape` is false if the caller supplied something that is not a mapping / pair list or supplied a level name that is not valid UTF-8 text, such as a number or a string holding a surrogate code point, whatever that level's value. On a tenant-scoped table this refuses the write as `rejected_invalid`; on a tenant-free table, if named on the write itself it is dropped and counted as `tenant_dropped` (and ignored if only bound on the handle).
4. **Eviction host log record (`FailureKind.evicted`)** (`FailureKind`, `AcceptRowByEvicting`): an evicted row is counted in its own table's `lost_evicted` and also emits `FailureCounted(counters: row.counters, kind: evicted)`, logging onset-then-total at `WARNING` on the evicted row's table (not the writing table), matching `StandardFacade` and `OnsetThenTotal` for all lost data.
5. **`""` or `None` for an extra tenant level on a write** (`Table.write_drops_tenant`, Writing section comment): because K7 says `""` means the level is missing, and the "None level" answer says the same of `None`, an extra level named on a write with either value does not trigger `tenant_dropped`.
6. **Multiple extra tenant levels on one accepted write** (Writing section comment): naming more than one extra level on a single accepted write increments `tenant_dropped` once (once per write, preserving `CountersMatchTheRows`: `c.tenant_dropped = c.tenant_dropped_rows.count` and `Row.tenant_dropped: Boolean`).
7. **Definition of "oldest queued row" for eviction** (`row_to_evict` black-box comment): a table's oldest queued row is the queued row with the lowest `position`, because positions strictly increase on acceptance whereas `observed_time` can tie under `ClockNeverMovesBackwards`.
8. **Refusal of a `max_row_size` that is `< 1` or not an integer** (`config`, `CreateConfluence`, `ConfiguredLimitsArePositive`, `Declaring.LoudFailure`, open question 16). The same refusal of a `queue_capacity` is answered, not Derived: the chosen "Limits" option keeps "the same refusals", which the note after the dialogs records.
9. **Tenant-free table declaring tenant levels** (`DeclareTable`): a tenant-free table declares no levels (`tenant_levels = []`), so a declaration combining `tenant_scope = tenant_free` with non-empty `tenant_levels` is refused loudly.
10. **Evicting a keyed state table's oldest queued row** (`AcceptRowByEvicting`): when a keyed state table is a fullest table and a smaller table writes at capacity, the keyed table's oldest queued row transitions `queued -> lost_evicted` like any other loss before storage (any previously stored value for that slot remains stored, and `has_newer_value` ignores lost rows).
11. **Explicit empty path `{}` on a write** (`AcceptRow` comment): under K4 ("Write replaces the path"), passing an explicit empty path `{}` on a write replaces the handle's bound path (making a scoped row `unattributed`, and triggering no `tenant_dropped` on a tenant-free table), rather than falling back to the handle's path; omitting `tenant` inherits the handle's path. Answered since, in the "Empty path" dialog: no longer Derived.
12. **`RunDiagnostics` fields under the shared queue limit** (`RunDiagnostics`): `queue_capacity` moves from per-table (`c.table.capacity`) to run level (`run.confluence.queue_capacity when run.reporter = production`), `run.queued_now when run.reporter = production` is exposed beside per-table `c.queued_now`, and per-table counters add `c.lost_evicted` and `c.discarded_writer_stopped`.

Added by the review:

- **What a row's size includes** (`size_of`, open question 21): the tenant levels the row stores count. The answer measures the row "as it is stored or sent".
- **Timestamp range and instant** (`fits`): a signed 64-bit count of microseconds, negative before 1970; the instant is the local time less the UTC offset its zone gives, including a local time a clock change skips or repeats.
- **Negative zero** (`fits`): `-0.0` fits a float column and is kept as given.
- **A string holding a surrogate code point as a tenant level value** (`SuppliedLevel`): not text. `None` is different: it counts as missing (item 13 below).
- **The raise with no run in force** (`DiscardWriteThroughClosedHandleInPython`, `NeverFailsNeverBlocks`, open question 37): item 15 below.

#### Additional Python-binding Derived details (in section 5 below, for ticket 42)

13. **`None` as a tenant level value (`{"org": None}`):** answered since, in the "None level" dialog: it counts as missing, like `""`. No longer Derived.
14. **Non-`Table` first argument to `client.write(bad, row)`:** counted as `discarded_foreign_table` (after closed-handle, no-run, and closing checks). No recorded answer covers it. A fake reporter in force records the write with no table (`None`), and the specification does not model it, whichever of `discarded_client_closed`, `discarded_closing` or `discarded_foreign_table` it ends as.
15. **Closed-handle raise without an active run:** in Python, writing through a closed handle counts in `discarded_client_closed` and raises `ClientClosedError` whether or not a run is in force.
16. **Subclasses for `datetime`, `list`, `dict`:** `datetime` subclasses fit `timestamp` (`isinstance(v, datetime)` with `v.utcoffset() is not None`, excluding plain `date`); `dict` subclasses fit rows/keys/tenants/JSON objects and `list` subclasses fit JSON arrays, matching Q14's `isinstance` subclass rule. `str` subclasses are accepted as dict keys too, in rows, keys, tenant paths and JSON objects, and are read as the text they hold.
17. **How a `TypedDict` declares columns:** `total=False` and `NotRequired[T | None]` also declare an optional column; `T | None` on a required field is refused at declaration; the exception is named `DeclarationError`. The answers cover only `NotRequired[...]` and a *value* of `None` in a required column. The refusal of `T | None` on a required field is answered since, in the "T | None" dialog; the rest is Derived.
18. **How `tenant=` declares levels:** the `Scope` field order is the level order, every field is a required `str`, `tenant=None` declares a tenant-free table, and leaving `tenant` out is how a declaration omits its tenant scope (which is refused, as settled). The "Typed keys" preview shows only `tenant=Scope`.
19. **Keyed tables' two dicts:** `SettingKey` and `Setting` share no field name (open question 20 already refuses two columns of one name). At a write, each dict holds only its own columns: a key column in the values dict, or a value column in the key dict, is an unknown column there and the write is `rejected_invalid`.
20. **Malformed rows:** a row, key or values argument that is not a `dict`, and a key that is not a `str`, are each `rejected_invalid`. Ticket 42 should say what happens when a write passes the wrong number of dicts for its table's kind: no answer covers it.
21. **Datetimes at the edges:** the instant is computed as the local time less `utcoffset()`, by arithmetic that cannot overflow, so an aware `datetime` whose UTC time falls before year 1 or after year 9999 fits. One whose `utcoffset()` raises does not fit, and the exception does not reach the caller.


### New gaps or contradictions found

1. **Tie-breaking among multiple fullest tables on eviction:** When two or more tables other than the writing table tie for the largest `queued_now` at full capacity, no answer says which tied table loses its oldest queued row. Left unspecified (`row_to_evict`, Derived). If deterministic test behaviour is wanted, picking the tied fullest table whose oldest queued row has the lowest `position` is the natural refinement.
2. **Zero and non-integer `max_row_size`:** refused like a bad `queue_capacity` (Derived, item 8 above). Tickets 39 and 40 can confirm it with the default.
3. **`{"org": None}` in a tenant dict:** answered: missing, like `""`.
4. **Explicit empty dict `tenant={}` on a write:** answered: it replaces the handle's path.
5. **Extra level with an empty value, `tenant={"extra": ""}` or `tenant={"extra": None}`, on a write:** Confirm whether `""` and `None` mean missing everywhere so no `tenant_dropped` fires (Derived above), or whether naming an undeclared key counts as `tenant_dropped` even with one of them.
6. **Multi-table handle typing under `Typed keys: "Both"` (maintainer UX caveat):** Under K5, one handle can bind `{"org": "acme", "env": "prod"}` and write to `jobs(org, env)`, `users(org)`, and `logs(tenant=None)`. If `get_client(tenant=...)` were rigidly typed to one table's `TypedDict`, one handle could not serve tables with different level subsets without type errors. Ticket 42 / planning should verify with `mypy` (strict) and `pyright` how `Table[R]`, `KeyedTable[K, V]`, `tenant=Scope`, `get_client(tenant=...)`, and `write(..., tenant=...)` type-check cleanly without hurting UX.
7. **Keyed-state split `Key` and `Value` `TypedDict`s vs flat `TableDefinition.columns`:** Under `Typed keys: "Both"` (`keyed_state(SettingKey, Setting, ...)` and `client.write(settings, {key}, {values})`), `SettingKey` and `Setting` must have disjoint field names (any overlap is a duplicate column name, refused at declaration under open question 20), and `TableDefinition.columns` is their union so `HandOver` still carries one flat set of columns (`ValuesPerDeclaredColumn`). Ticket 42 should state this explicitly.
8. **Duplicate level names in a list-of-pairs host (post-MVP):** Python uses `dict` (unique keys); if a future non-Python host passes a list of `(name, value)` pairs, duplicate level names in one supplied path have no rule yet. This is now open question 38.
9. **Open question 4 under ordered tenant levels (deferred):** Open question 4 ("does one capture replace one tenant's rows or every tenant's?") now also has a prefix-replacement possibility (e.g. all rows under `org=acme`), as research 30 noted; worth carrying when snapshot state is revisited after the MVP.
10. **Deferred tickets 04 and 05 partially superseded:** Tickets 04 and 05 were written assuming a per-table queue bound was the default. Q8's fair-sharing answer ("Drop from the fullest" under one shared 10,000-row total) replaces the per-table default in the specification; those tickets (not edited here) will need updating if revisited after the MVP.
11. **`CONTEXT.md` worked examples and Scenario 2:** `.scratch/client-spec/CONTEXT.md` (not edited here) still illustrates single-string tenants and independent per-table queues in its historical worked examples.
12. **`max_row_size` default still blocks full limit planning:** By Q5 (`"Encoded size, later"`), open question 21 and the narrowed open question 16 wait on tickets 39 and 40 to pick the encoding, unit, and default `max_row_size`.
13. **Open question 37 Rust half vs Q2:** Open question 37 was narrowed to its Rust half, which waits until Rust hosts are supported after the MVP (alongside deferred open question 31).
14. **Counter naming consistency:** `discarded_writer_stopped` is a per-table counter whose prefix (`discarded_`) was previously used only for confluence-wide counters. The maintainer chose that exact name in Q7, so the specification uses it verbatim.


### What ticket 40 must carry for tenant levels (and row size)

1. **Hand-over schema metadata (`TableDefinition.tenant_levels`):** How each table's `tenant_scope` and ordered `tenant_levels` list (`[]` for tenant-free tables) are encoded in the hand-over wire format.
2. **Hand-over row metadata (`Row.attribution` and `Row.tenant`):** How each offered row carries `attribution` (`attributed | unattributed | untenanted`) and `tenant` (ordered `(name, value)` pairs in the table's declared order when `attributed`, empty/absent otherwise). `Row.tenant_dropped` is NOT handed over.
3. **Optional column translation boundary:** Confirm that `HandOver` keeps tenant levels beside `row.values` so `ValuesPerDeclaredColumn` stays untouched, and any optional materialisation into columns or Hive-style object-storage paths happens downstream in the collector (behind `Excludes`).
4. **Open question 20 (names):** Decide whether tenant level names obey the same character grammar (ASCII letters, digits, underscores), length limit and unit, case-folding rule, reserved words, and collision check against client-added hand-over fields as namespace, table, and column names. (Already settled by K2 and modelled in `DeclareTable`: empty level name, repeated level name within one table, and collision with any column name of that table are refused loudly.)
5. **Test receiver verification:** The minimal test receiver must record and allow asserting on each table's `tenant_levels` in declared order, each attributed row's ordered `(name, value)` levels, unattributed/untenanted rows having no levels, and keyed-state latest-value hand-over per `(resolved tenant path, key)` slot.
6. **Out of client scope (research 30 item 7):** Downstream projection, partitioning, and per-tenant / prefix access control stay outside the client specification (`Excludes`).
7. **Row size (from Q5 and narrowed open question 16):** Together with ticket 39, settle open question 21 (the exact encoded row-size measure and unit) and the remaining piece of open question 16 (the default `max_row_size`). The measure sees the tenant levels a row stores, which have no length limit of their own (Derived: they count). Whether the client's own fields count is open.


### Python row shape, typed keys, API, and value rules (for ticket 42)

#### MVP scope

- **Table kinds (Q1 + follow-ups (a) and (c)):** Time series and keyed state tables. Declaring a `snapshot_state` table is **refused loudly** in the MVP (open questions 4 and 5 deferred until after the MVP). For keyed state tables, **application code cannot remove an entry, only replace it** (`"explicit deletes will not be a thing."`; no explicit deletes and no tombstones).
- **Host languages (Q2 + follow-up (b)):** Python hosts only. Decision 0003 stands (`transectpy` reaches `libtransect` through `transect`), and the Rust client crate supports no Rust host yet. Open questions 13 and 31 are deferred until after the MVP; open question 37's Rust half stays open.
- **Core-to-binding logging (follow-up (b), OQ 31 deferred):** The core (`libtransect`) hands its log records to the Python binding (`transectpy`) directly, **with no Rust logging crate** (`log` / `tracing` are not added for the MVP). `transectpy` emits those records through Python's standard `logging` module under the client's logger name with no handlers attached (not even a `NullHandler`).
- **Accepted interim behaviours for the MVP (Q17):** Open questions `9, 22, 23, 27, 28, 29, 33, 34, 36`.
- **Deferred until after the MVP (follow-ups (a) and (b)):** Open questions `4, 5, 13, 31`.

#### Python API basis (Q12, Q8, Q11, Q13, follow-up (b))

- **Three core calls (from the prototype sketch):**
  1. `confluence = Confluence(Config(...))` (or `Confluence()` once `max_row_size` has a default).
  2. `with confluence.establish(reporter):` where `reporter` is `Production(...)` or `Fake()` (closed set — no open `Reporter` protocol, per open question 34 accepted for MVP; `Production`'s arguments follow tickets 39 and 40).
  3. `with confluence.get_client(tenant=...) as client:` (single-thread/task rule documented and not checked, per open question 27 accepted for MVP).
- **No environment-variable configuration:** `TRANSECT_QUEUE_CAPACITY` and `TRANSECT_MAX_ROW_SIZE` are not taken from the sketch.
- **`Config`:**
  - `queue_capacity: int = 10_000` — one shared total across all tables per data writer.
  - `max_row_size: int` — no default yet (waits on tickets 39 and 40 for open questions 21 and 16).
  - Limits come from `Config` only; table declarations carry no `queue_capacity` or `max_row_size`.
  - Bad values fail loudly at `Config()`: `ValueError` for one `< 1`, `TypeError` for one that is not an `int` or is a `bool` (answered for `queue_capacity`, Derived for `max_row_size`).
- **Closed handle write (Q13):** Counted in `confluence.discarded_client_closed` (and recorded by `Fake` if a run is in force), then raises `ClientClosedError(RuntimeError)` (Derived: raises whether or not a run is in force).
- **Logging (Q11 + follow-up (b)):** The core hands its log records to the Python binding directly with no Rust logging crate; the Python binding emits them via Python's standard `logging` facade under the client's logger name and attaches **no handlers — not even a `NullHandler`** — so an unconfigured host sees `WARNING` records on standard error via Python's default behaviour.

#### Python row shape and typed keys (Q10 + Typed keys: `"Both"` + follow-up (c))

- **Time series table declaration and write:**
  - Columns declared from a `TypedDict` class:
    - Required column: `field: T`.
    - Optional column: `NotRequired[T]` (or `total=False`), optionally `NotRequired[T | None]` (Derived, except `NotRequired[T]`).
    - `T | None` on a required field is refused loudly at declaration (the name `DeclarationError` is Derived).
  - Tenant levels declared via `tenant=Scope` (a `TypedDict` whose field definition order is the table's declared level order; every field is required `str`), or `tenant=None` for a tenant-free table; omitting `tenant` is refused loudly (Derived, item 18).
  - Empty level name, repeated level name within one table, or level name colliding with any column name of that table is refused loudly at declaration. Different tables may share level names.
  - Declaration: `request_log = confluence.time_series(RequestLog, namespace=..., name=..., tenant=Scope)` (table naming defaults belong to ticket 40).
  - Write: `client.write(request_log, row, *, tenant=None) -> None`.
- **Keyed state table declaration and write:**
  - Key columns and value columns declared from two `TypedDict`s:
    `settings = confluence.keyed_state(SettingKey, Setting, namespace=..., name=..., tenant=Scope)`.
  - `SettingKey` must be non-empty, all fields required (no `NotRequired` or `None`), no `float` or `Json` columns (open question 20), and its field names must be disjoint from `Setting` (Derived, item 19) and from `tenant` level names (refused loudly at declaration).
  - Write: `client.write(settings, key_dict, values_dict, *, tenant=None) -> None`. Each dict holds only its own columns; one in the wrong dict makes the write `rejected_invalid` (Derived, item 19).
  - No delete method or tombstone mechanism: application code cannot remove a keyed state entry, only replace it (`"explicit deletes will not be a thing."`).
  - Every keyed write takes a place in the shared queue (no coalescing, Q9); slots are identified by `(equal resolved tenant path in declared order, equal key)`, with unattributed rows forming a group of their own (K6).
- **Snapshot state tables:** Declaring one is refused loudly in the MVP (no declaration helper or raises loudly if attempted).
- **Runtime row and table checks (never raise on write, except closed handle):**
  - A row (and key dict) is a Python `dict` (subclasses included) whose keys are column names, as `str` or a subclass of it (Derived, item 16). A non-`str` key, or an argument that is not a `dict`, is `rejected_invalid` (Derived, item 20). Missing required keys, unknown keys, or wrong value types never raise: the whole write is refused and counted as `rejected_invalid` (eliminating sketch divergence D7).
  - A first argument to `write` that is not a table of the handle's confluence (including a non-table object — Derived) is counted in `discarded_foreign_table` (after closed-handle, no-run, and closing checks).
  - Tenant path at runtime is a Python `dict` (ordered map), and a list of pairs is not accepted as one (Derived: an invalid shape). A key that is not a `str`, or that holds a surrogate code point, also makes the shape invalid, whatever its value (Derived, item 3); the table's declared level order is what is stored regardless of the `dict`'s insertion order. Extra levels on the handle are ignored and not counted; extra levels named on the write itself are dropped, counted in `tenant_dropped`, and logged (K5), unless their value is `""` or `None` (Derived, item 5). A write's `tenant` replaces the handle's whole path (K4).
  - *Maintainer UX caveat to verify in planning:* typed keys and typed tenant `TypedDict`s are adopted *"as long as it doesn't end up being too much of a pain and detracting from the user experience, as long as it generally adds and improves correctness."* Specifically verify `get_client(tenant=...)` accepting dicts/TypedDicts across multiple tables with different level subsets, and `mypy` strict / `pyright` inference on `Table` and `KeyedTable`.

#### Python value rules for every column type (Q14, Q15, Q16, K7)

Nothing is converted. Any value that does not fit makes the whole write `rejected_invalid`.

| Column / field | Fits | Does not fit |
| --- | --- | --- |
| `boolean` | `True`, `False` | `0`, `1`, `numpy.bool_`, anything else |
| `integer` | `int` (subclasses such as `IntEnum` included) in `[-2**63, 2**63 - 1]` | `bool`, `int` outside signed 64-bit range, `float` (including `3.0`), `numpy.int64` (not an `int` subclass) |
| `float` | Finite `float` (subclasses such as `numpy.float64` included); `-0.0` as given (Derived) | `NaN`, `inf`, `-inf`, any `int` or `bool` |
| `text` | `str` (subclasses such as `StrEnum` included) valid as UTF-8 (no surrogate code points, paired or not; U+0000 is valid) | `str` holding a surrogate code point (e.g. from `surrogateescape`), `bytes` |
| `bytes` | `bytes` (subclasses included) | `bytearray`, `memoryview`, `str` |
| `timestamp` | Any aware `datetime` (`isinstance(v, datetime)` with `v.utcoffset() is not None`, subclasses included — Derived); stored as the UTC instant in microseconds since the Unix epoch (e.g. `14:00+02:00` -> `12:00 UTC`; zone/offset not kept), before 1970 included; `fold` is honoured, and a local time a clock change skips fits too (Derived, item 21) | Naive `datetime`, `datetime` whose `utcoffset()` is `None` or raises (the latter Derived), plain `date`, `int`, `float`, `str` |
| `json` | Python JSON-shaped values: `dict` (with valid-UTF-8 `str` keys and JSON values), `list` of JSON values, valid-UTF-8 `str` (stored as a JSON string, e.g. `"hello"`), `int` in `[-2**63, 2**63 - 1]` (not `bool`), finite `float`, `bool`, and nested `None` (JSON `null` inside a `list` or `dict`); subclasses count as their base type (Derived); acyclic, nesting depth `<= 128` (Derived: scalar or `None` = 0, empty `list`/`dict` = 1, otherwise one more than the deepest member; a value that appears in several places is not circular). Top-level `None` means the column value is left out (same as absent). | `tuple`, `set`, `bytes`, `datetime`, `NaN`, `inf`, `-inf`, `int` outside signed 64-bit range, non-`str` dict keys (or keys holding a surrogate code point), circular references, nesting depth `> 128`, any other object |
| Optional vs required column | `None` in an optional column is the same as leaving the key out (including for `json`) | `None` in a required column (including a required `json` column) |
| Tenant level value (K7) | Any valid UTF-8 `str` (subclasses such as `StrEnum` included), non-empty (`!= ""`), compared exactly (case not folded, nothing trimmed). `""` or `None` means that level is missing (causing `unattributed` on a scoped table that declares it). An undeclared level with either value is ignored and not counted (Derived, item 5). | Any non-`str` (e.g. `42`) or a `str` holding a surrogate code point (Derived): if the table declares that level, the write is `rejected_invalid`; if the level is undeclared and on the write itself, it is dropped and counted in `tenant_dropped` |

### Review

One key moment, before hand-back, in two rounds. "C" is a conformance finding and "B" a breakage finding. Of 18 findings, 17 were valid, 1 was invalid and none was out of scope.

- **Conformance:** Codex 0.174.0 with `gpt-6-astra`, high effort, in a read-only sandbox.
- **Breakage:** `agy` 1.5.25 with `gemini-4-neon-high`, fenced in default mode with writes denied. It ran on copies outside the worktree, and their hashes were unchanged afterwards. The evidence of its model is the flag.
- **Why these tools:** the ticket names both reviewers and their lenses.
- **Triage:** separate Claude Opus 5.5 subagents.
- **Authors:** Claude Opus 5.5 (high) drafted the change in a remote Antigravity session, and Gemini 4 Neon (xhigh) edited it there. So one reviewer's model also wrote part of the change. The review ran in fresh sessions.

| Round | Finding | About | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1 | C1 | A new row's position came out one above `last_position` | Valid, high | Both accepting rules bind `next_position` first and use it twice. |
| 1 | C2 | A list of pairs can repeat a level name | Valid, medium | New open question 38. No rule covers such a path yet. |
| 1 | C3 | `T \| None` on a required field was not marked Derived | Valid, medium | Marked Derived, then put to the maintainer: "Refuse it (Recommended)". |
| 1 | C4 | Question 23 was accepted on a shorter description | Invalid | The line covers what question 23 asks. Ticket 11, statement 12 confirmed the rest. One clarifying sentence was added above. |
| 1 | C5 | The glossary's "Dropped tenant" left out empty values | Valid, low | Glossary corrected, and again in round 2. |
| 1 | B1 | `size_of` could not see the tenant | Valid, high | It now takes `bound`. That stored levels count is Derived. |
| 1 | B2 | JSON depth and shared values were unclear | Valid, medium | Both are defined (Derived). |
| 1 | B3 | Timestamp edges were unclear | Valid, medium | Range and arithmetic stated (Derived). Times finer than a microsecond are new open question 39. |
| 1 | B4 | A first argument that is not a table | Valid, medium | False citation removed. The counter stays Derived (item 14), and the specification does not model the call. |
| 1 | B5 | Open question 16 lost its part on valid values | Valid, medium | Restored: answered for `queue_capacity`, Derived for `max_row_size` of 0 or not an integer. |
| 1 | B6 | Repeated level names | Valid, medium | Same as C2. |
| 1 | B7 | Keyed tables' two dicts, and `str`-subclass keys | Valid, low | Stated (Derived, items 16, 19 and 20). |
| 1 | B8 | Choices with no Derived mark | Valid, low | Marked (items 17 to 20, and in the specification). |
| 2 | C1 | `None` as a missing level had not reached the glossary and this hand-back | Valid, low | Both corrected. |
| 2 | B1 | The same, and comments that named only `""` | Valid, medium | Comments, item 5, gap 5 and the value table now name `None`. For an undeclared level it is Derived. |
| 2 | B2 | A surrogate in a tenant dict's key; "lone" surrogates | Valid, medium | Such a key is not a text level name, so the path's shape is invalid (Derived). Any surrogate code point is meant, paired or not. |
| 2 | B3 | Two different tests for an aware `datetime` | Valid, low | One test now: `v.utcoffset() is not None`. |
| 2 | B4 | The raise with no run in force was Derived here and unmarked in the specification | Valid, low | Marked Derived in the specification, at the rule, the guarantee and open question 37. |

**Changed between the rounds.** After triage of round 1, the coordinating agent, Claude Opus 5.5, replaced the triager's eviction helper fields with the black box `row_to_evict`, because the pinned checker reported `lost_evicted` as never assigned. Round 2 reviewed that form.

**Not reviewed again.** The fixes for round 2 had no third round: two is the most `REVIEW.md` allows.

**Open point.** `StoreRow` with `ReplaceKeyedValue`, and `Run.created` with `AttachRun`, rely on chained rules being atomic. The language reference does not guarantee that. Between the two rules, `OneStoredValuePerSlot` or `TheRunInForceIsTheLatest` could be broken for a moment. Both were on main before this ticket, and it does not change them.

### Gates and the unticked box

- The box on the rules stays unticked: the answer to open question 21, "Encoded size, later", gives no measure to model, so `size_of` stays a black box until tickets 39 and 40. The answers to 2, 3, 16, 24, 30, 32 and 37 are modelled. The first box is ticked with the same reservation: 21 was answered by deferring it, not by what the MVP supports.
- Tickets 04 and 05 were written for a bound per table. The shared limit chosen here replaces that default, so both need rereading if they are taken up after the MVP.
- Baseline: `just check` on an untouched worktree with the same files as `1254dd1` (`954d1e8`) ended "All checks passed and the worktree is unchanged."
- With every change in place and before the commit, `just check` ended "All checks passed and the worktree is unchanged."
- After the first commit the maintainer was asked whether `CONTEXT.md` should record this ticket's decisions, and answered "Add a dated note (Recommended)" on 2026-12-08 (UTC). It is under "The pre-MVP tickets".
