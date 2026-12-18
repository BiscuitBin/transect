# Client specification: shared context for the tickets

Read this before picking up a ticket in the issues folder beside it. It holds what the elicitation of the client specification produced that the specification itself does not carry: the maintainer's standing guidance, their leanings, the evidence gathered, worked examples, and what was deliberately left without a proposal ticket. It also holds two things the tickets share: the rule for citing another system, and the list of research files the tickets write.

Nothing here is a decision. The specification is a proposal, its open questions are open, and a leaning is not an answer. The elicitation ran from 2026-11-14 to 2026-11-18 (UTC). Since 2026-12-01, dated notes record what ticket 20 decided; the specification holds each decision. "The pre-MVP tickets" records the maintainer's answers of 2026-12-07, which are settled.

## How to work a ticket

- Every ticket but two delivers a proposal or findings. Ticket 09 retires a piece of repository tooling, and ticket 42 drafts a decision record. None adds product code, and none closes an open question: the maintainer does that.
- Tickets 12 to 17 research why the systems the specification already leans on behave as they do. They report, and recommend no answer to an open question.
- Read the handbook page on working with the specifications first. It says what an unmarked statement, a "Derived" statement and an `open question` each mean, and which recipes gate the specification.
- A ticket names open questions by number and gist. Numbers shift when a question is removed, so trust the gist.
- Tickets 03 to 08 and 10 are deferred until after the MVP, and each names what must be decided first. Since 2026-12-07, ticket 39 takes up ticket 03's subject. Tickets 01, 02 and 12 to 17 can start once web research is authorised. Tickets 09 and 11 wait on the maintainer.
- Before a ticket leans on another system, read "Citing a comparable" below. What a ticket finds about other systems goes in its research file, listed under "Research files".
- Each ticket names its key moments for an adversarial review. The procedure is `REVIEW.md`, beside this file.
- Append a "Hand-back" section to the ticket when its work is done. Where the ticket has a research file, the hand-back summarises it and points to it.
- Of the files in this folder, a ticket writes to itself and to its own research file, and edits no other file that already exists here: not this file, not `REVIEW.md`, not another ticket or its research file. Tickets worked in parallel worktrees then never change the same file.
- A new ticket puts its key fields directly under its title, before "What to build": `**Status:**`, `**Blocked by:**` and, where there is one, `**External precondition:**`. Tickets 01 to 19 carry them near the end; do not copy that order. The maintainer asked for this on 2026-12-01.

## The pre-MVP tickets

Tickets 34 to 45 clear what blocks planning the MVP. Tickets 34 to 42 were written on 2026-12-07, ticket 43 on 2026-12-08, and tickets 44 and 45 on 2026-12-09. Planning the build comes after them.

### The maintainer's answers of 2026-12-07

Do not ask these again.

From the request that started the tickets, verbatim:

- "The first application is a Python background-task project. A parent process runs each task in a separate process through subprocess calls. It doesn't use forked workers."
- "The parent and the task processes all write rows through Transect."
- "The MVP is done when rows are stored locally, pushed to a minimal test receiver and confirmed by it. A real collector and object storage come later."

Asked whether the MVP should include keyed state tables, given that a parent's "queued" and a task's "done" would come from two processes, verbatim: "We are not trying to solve ordering problems across processes, at least not to that degree. It should be on the user to model their usage correctly to avoid that, e.g. if the parent is marking the "queued" status then the parent should also hanle "done." Overall state tables should not be used for that use case." This does not say whether keyed state is in the MVP: ticket 38 asks.

On the order of work, they chose "Measure, then decide": the storage candidates are measured before the process model and the storage engine are decided together, and the small questions are settled alongside the measuring.

On the storage candidates, verbatim: "We can do a comparision between duckdb, sqlite, plain file (maybe jsonl), and apache arrow (maybe feather?). Do draw on this comparison to help bootstrap the comparision: https://github.com/BiscuitBin/rove/pull/12 . Create seperate tickets for each option so that they can be done in parrallel, then a final comparison/decision ticket."

On the first application, each answer is the option chosen:

- Tasks running at once: "Up to 8".
- How long a typical task runs: "A wide mix", from under a second to minutes.
- Rows one task writes: "100,000 or more".
- Whether the application uses DuckDB itself: "Yes". The version was not given.

When `agy` or Codex cannot run a review, they chose "Fall back and say so". They kept two measurements the draft review added: deleting rows from a store still being written, and the bundled SQLite beside Python's own `sqlite3`.

On reviews, verbatim: "I want you to request adversarial reviews of the tickets from Antigravity (`agy` Neon) and codex (Astra). I also want you to, in the tickets themselves, encode the same request."

`rough_ideas.md` says that short-lived jobs are not part of the first deployment. The first answer replaces that.

### What ticket 38 decided (2026-12-07)

The specification holds each decision, and ticket 38's hand-back the answers. Where older text in this file differs, these replace it.

- A tenant is an ordered path of named levels, and each tenant-scoped table declares its own.
- One shared queue limit per data writer, 10,000 rows by default. When it is full, the fullest table loses its oldest queued row. If the table being written to is itself the fullest, or tied for it, the new row is refused.
- The MVP has time series and keyed state tables, and Python hosts only.
- Tickets 39 and 40 now own open question 21, and the default maximum row size in open question 16.
- Open questions 38 and 39 wait until a host other than Python is supported. Ticket 41 has since settled 39.

### What ticket 39 decided (2026-12-08)

The specification holds each decision, and ticket 39's hand-back the answers. Where older text in this file differs, these replace it.

- The local store is DuckDB, bundled. The comparison had recommended SQLite; the maintainer's reasons are in the hand-back.
- Each process stores and pushes its own rows. A sweeping run, such as the parent's, also pushes what finished and killed tasks left.
- A run writes a series of database files. Each is pushed, confirmed and then deleted whole. A keyed value replaces an earlier one only within a file.
- The end of establish stores what is queued, within 2 seconds by default.
- Disk limits: 100 MiB for each run and 1,000 MiB for the root, by default.
- The MVP's platforms are Apple silicon macOS and glibc Linux on x86_64 and aarch64, with a check on `wolfi-base`. Ticket 42 records how this narrows decision 0007.
- The first application runs in one container, and its disk goes when the parent does.
- After the MVP, the maintainer wants one database, one writer and one pusher, with every other process sending rows to it.
- Ticket 40 now owns open question 21, and the default maximum row size in open question 16.

### What ticket 40 decided (2026-12-08)

The specification holds each decision, and ticket 40's hand-back the answers, the exact form of a push and the check that shows the MVP is done. Where older text in this file differs, these replace it, the worked hand-over examples above all.

- A push sends one closed DuckDB file, whole, over plain HTTP. The layout inside the file is now a contract.
- The receiver confirms a whole file. It recognises a repeat by run id and file number. A push no longer carries a last position.
- A file is dropped only if the receiver clearly refuses it. Any other failure is retried, with exponential backoff and jitter.
- A file is closed after 5 minutes or at 25 MiB. A sweeping run looks for leftovers every 5 seconds, and makes a final push by default.
- A row may be up to 256 KiB of value bytes. The queue holds 10,000 rows or 64 MiB, whichever comes first.
- Names are lower case, up to 63 characters. The client's own columns start with `_transect_`.
- The real collector will run in the same cluster or network. Encryption and sign-in may come later.
- What a push says about who produced its rows is designed before the MVP, in ticket 43. OpenTelemetry trace and span ids come after the MVP.

### What ticket 43 decided (2026-12-08)

The specification holds each decision, and ticket 43's hand-back the answers, the layout it adds to the file and a worked example. Where older text in this file differs, these replace it.

- A production establish takes the producer settings as one object of their own. The service is required. The host name and the process id are detected by default, and the host can replace the host name or turn either off. A process role and the parent's run id are optional. Establish fails loudly if the settings or the service are missing, or if any value given is malformed. A value left out is fine. The fake reporter takes no producer settings.
- Each pushed file has a `transect.producers` table, with one row for each run whose rows it holds, and every data row carries `_transect_run_id`. The producer id is the run id, so rows stay distinct when databases are combined later.
- The component is who declared a table. A declaration may carry one, with a required name and an optional version. It is set by a third-party library itself and kept in the table's definition in the file.
- Establish returns the run, and the host reads its id from it for its log events. A task logs its own run id, and may pass the parent's in its producer settings.
- A receiver answers 500 to a file whose producer data is broken. Such a file is kept and retried until it is confirmed, refused or removed at a disk limit.

### What ticket 45 decided (2026-12-10)

The specification holds each rule that changed. Ticket 45's hand-back holds the answers, the layout table that replaces the ones in tickets 40 and 43, the request, a worked example and a union example. Where older text in this file differs, these replace it.

- The pushed file stays layout version 1 and declares no SQL constraint or index. Run ids are UUID. Observed times and declared timestamps are TIMESTAMPTZ. The attribution stays VARCHAR, and the integers stay signed. Each tenant level is a column of its own, `_transect_tenant_<level>`, in place of `_transect_tenant`.
- Declared json values and each table's definition are VARCHAR holding compact JSON text, with every object's keys sorted, one JSON encoding for the whole file. Nothing in the file is VARIANT, because AWS's and GCP's managed Iceberg do not support it. The collector may convert to VARIANT itself, for example for DuckLake.
- A push is `PUT <endpoint>/v1/runs/<run id>/files/<file number>`. A first store answers 201 and a repeat 200, each with the confirmation body, and the client confirms on either.
- Every receiver compares a repeat's SHA-256 with the stored file's. One that differs is refused with 422, so the file is dropped and its rows are counted lost. The real collector may keep only recent hashes, but never forgets that a file was stored; it confirms a repeat whose hash it no longer holds without comparing.
- `transect.tables` gains no run id or file number. A reader that unions files takes them from each file's `transect.file`.
- At the maintainer's request, a remote run measured the write path and read the prior art on repeat checks. Ticket 45's research file holds its findings.

### What ticket 41 decided (2026-12-12)

The specification holds each decision, and ticket 41's hand-back the answers, the trace of the first application and the gaps. Where older text in this file differs, these replace it.

- After a failed store, the data writer tests the open file with a trivial query. It changes to a new file only if that fails. If a new file cannot be opened, the batch that needed it is dropped and counted, like any failed store. Opening a file commits the layout's tables and the file's row in `transect.file`, in one transaction and before any batch.
- A batch whose store reported an error counts as lost, and may still be delivered if it reached the disk. At the shutdown limit, the rows of an undelivered file whose delete has not returned count as lost too. Counts can be too high, never too low.
- Pushing, deleting and sweeping go on after the data writer has died. This replaces what ticket 11 confirmed, that nothing is purged then.
- A run judges for itself whether a file can be read, its own files and leftovers alike. A later run may push one that an earlier run could not open.
- A leftover that was closed cleanly is pushed without being opened. It goes to the sweeping run's endpoint.
- Over the root's disk limit, leftovers go in the order they would be pushed: runs take turns, each gives its oldest file, and a deleted file uses a turn. Live runs' files count towards that limit. A file closed because of a run's own limit gets one push attempt, in its ordinary turn, before it may be deleted.
- A refusal is logged when it arrives, and its rows are counted when the file is deleted.
- Without a final push, the end of establish waits for neither a push nor an opening already running. This and returning at the shutdown limit are the exceptions to structured concurrency.
- A receiver checks the format version first, then whether it already holds the file, and the contents only of a file it does not hold. This binds the test receiver and the real collector.
- Times stay in microseconds, and what is finer is cut off. This closes open question 39.
- A Python write called wrongly is dropped and counted, and does not raise. A tenant key that is not text is an extra level, and does not refuse the row.
- A confluence keeps each table's definition for as long as it lives.
- Of the statements still marked "Derived", the maintainer chose to see "Only the risky ones". The rest keep the marker and are unconfirmed.

### What ticket 42 decided (2026-12-16)

Decision 0013 holds each decision, and ticket 42's hand-back the answers. Once it is merged to main, it adopts the MVP's part of the specification and authorises code for it. Where older text in this file says that nothing is adopted or that the specification is only a proposal, decision 0013 replaces it.

- A "Derived" statement in the adopted part is a working default. The build may change one only if that leaves the maintainer's answers, which rows are accepted, lost or counted, the file, the request and the Python API as they are, and loosens nothing in how the MVP's done check is run and compared. Anything else goes to the maintainer first.
- The seven Derived statements ticket 41 set apart are confirmed. The second half of the seventh, that the size on disk is checked after a failed batch too, was not put and stays Derived.
- The build proposes the whole public Python API once, as the stub, and the maintainer approves it before any public name is built.
- The host name is read in the core, through the `gethostname` crate.
- Decision 0007 drops x86_64 macOS. musl Linux waits until after the MVP.
- The register keeps one Product entry: whether forked workers are ever supported.

### Order and ownership

| Ticket | Delivers | Blocked by | Open questions it owns |
| --- | --- | --- | --- |
| 34 | Measurements of DuckDB | none | none |
| 35 | Measurements of SQLite | none | none |
| 36 | Measurements of a plain file | none | none |
| 37 | Measurements of Apache Arrow | none | none |
| 38 | The small questions, Python rows and accepted behaviour | none | 2, 3, 16, 21, 24, 30, 32, 37; accepts 9, 22, 23, 27 to 29, 33, 34 and 36; defers 4, 5, 13 and 31 |
| 39 | The storage comparison, the process model, shutdown and the storage engine | 34 to 38 | 1, 6, 8, 17, 26, 35 |
| 40 | The hand-over and the test receiver | 39 | 15, 20, 25 |
| 43 | What a push says about its producer | 40 | 40 |
| 44 | Findings on the file layout's types and constraints, and the push request | 43 | none |
| 45 | The file layout's types and constraints, and the push request | 44 | none |
| 41 | The specification, checked for the MVP | 38 to 40, 43 and 45 | none |
| 42 | The decision record, for approval | 41 | none |

Tickets 34 to 38 can all run in parallel: 34 to 37 do not edit the specification, and share `STORAGE-MEASUREMENTS.md` so that their results can be compared. The rest run one after another, because each edits the specification, except ticket 44, which reports to ticket 45. On 2026-12-09 the maintainer asked for tickets 44 and 45, before ticket 41, to review the Derived types and constraints of the file's layout and the push request. Ticket 39 takes up ticket 03's subject. Ticket 08 keeps forked workers. `DRAFT-REVIEW.md` records how these tickets were reviewed as drafts.

### The spike and the decision record

- **The spike.** "Tickets 34 to 37 may build and run throwaway measurement code under `ai_tmp/`, outside the Cargo workspace, with its own dependencies and commands. The code is never committed and is not a design. Only its findings are kept, in each ticket's research file." The maintainer approved this text for one measuring ticket, and then asked for one ticket per candidate.
- **The decision record.** Ticket 42 drafts one. It adopts nothing and authorises no code until the maintainer approves its text in a recorded answer and it is merged to main. Tickets 34 to 41 and 43 to 45 write no decision record and authorise no code.

### How tickets 38 to 41, 43 and 45 put a question

- Use `AskUserQuestion`, at most four questions at a time. Put a question that depends on another's answer in a later dialog.
- Each question makes sense on its own, in plain language. It says what changes with each choice and what it costs, and it recommends one, with the reason. Tickets 20 and 26 recommended nothing. The maintainer asked for recommendations in the session that wrote these tickets, and its author extended that to the tickets.
- Show the specification text a choice would leave where the wording matters.
- "Leave it open" is always allowed. For a question that blocks the MVP, say that planning stays blocked.
- Record each question and answer verbatim, with its date, in the hand-back before the first review.
- Carry each answer into the rules in the same ticket, with the `tend` skill. Do not leave it as "Settled" text that the rules do not model. Mark anything filled in "Derived". Update the glossary, the handbook's count of open questions and every comment that cites a removed question.
- Use the research files already here for what other systems do, as "Citing a comparable" says. These tickets do not browse the web. Ticket 44, which researches for ticket 45, may, where web research is authorised.
- A new gap goes to the maintainer, or becomes an open question with a ticket that owns it.

## Standing guidance from the maintainer

Given during the elicitation, and meant to steer every later choice:

- Prefer coordination-free, or at least low-coordination, solutions. In the maintainer's words: "as much as possible we should strive for coordination free solutions or at least low coordination."
- Keep the MVP as simple as possible while sufficient and correct, without closing off later options. On forking: "we want make sure we do not design the api in a way that will overly limit our options in the future".
- The client never harms the host application: a queue is bounded and never blocks the worker.
- Where practice exists, follow it rather than invent. On logging to the host's logs: "we should generally follow best practice and do what most other frameworks and libraries do. We shouldn't be novel here".
- When a choice is open, look at what comparable systems do first, then weigh it against what this client wants: "it's good to factor in what others have done before."
- One behaviour for Rust and Python. The maintainer asked whether the confluence, establish and client-handle shape is idiomatic Rust. The agent answered that it is: the facade pattern of the logging and metrics crates, with a `with` block mapping to a guard value or a closure scope. That answer came from the agent's own knowledge and no survey was run. Ticket 16 checks it.

## Citing a comparable

A comparable is any other system, library, framework or platform whose behaviour is offered as a reason for this client's. The maintainer asked for the reason behind a comparable's behaviour to be captured before anything leans on it: "before we try to justify a decision within our design based off of what some other thing did, let's make sure that we capture the why behind. Why the other thing is doing it the way that they are."

The rule: a comparable justifies a proposal only with a reason its own authors stated, and an argument that the reason fits this client. Without both it may inform a proposal, and the text that cites it says "informs", not "because".

For each comparable, a research file records:

- **What it does**, checked now from a primary source: official documentation, a specification, or source code at a named version. Give the link and the date it was read. The surveys under "Evidence gathered during the elicitation" kept no links, so what they say is checked again, not assumed.
- **The stated why**, in its authors' own words: a design document, a proposal such as a Kafka or OpenTelemetry enhancement proposal, a specification's rationale, an issue or pull request thread, a commit message, a maintainer's post or talk. Quote the passage and link it.
- **An inferred why**, where the researcher worked a reason out and no author stated it. Label it "Inferred". It may inform a proposal and never justifies one.
- **"No stated rationale found"**, where that is the result, with where was looked. It is a valid finding, not a failure to report.
- **The constraints behind the choice**: the system's deployment model, the guarantees it promises, its failure model, and the history that led to it.
- **Costs and dissent**: known regrets, later reversals, and at least one comparable that chose otherwise, with its why.
- **Fit**: which of those constraints hold for this client and which do not. A leaning recorded under "Leanings, not decisions" (a pull, DuckDB, ephemeral pods) is cited as a leaning, not as a fact. Since 2026-12-01 a pull is no longer a leaning: the maintainer decided a push (ticket 20).

Anything no primary source confirmed is marked "Unverified". A claim that turns out to be wrong is reported as wrong, with the source that shows it.

## Research files

One file per ticket that may cite another system, under `research/` beside this file. A file is created by the agent that works its ticket and does not exist before then. Tickets 09 and 11 cite no other system and have none. Tickets 38 and 40 to 43 cite only the files already here and have none. Ticket 45 was to have none too, but during its dialogs the maintainer asked for a remote run to measure the write path and to read the prior art on repeat checks, so its file holds those. The files of tickets 34 to 37 hold measurements, in the form `STORAGE-MEASUREMENTS.md` gives, and ticket 39's compares them. A proposal ticket writes its file only if the proposal cites a comparable.

| Ticket | Research file |
| --- | --- |
| 01 | `research/01-who-stamps-a-rows-time.md` |
| 02 | `research/02-a-tenant-named-for-a-tenant-free-table.md` |
| 03 | `research/03-a-configurable-wait-at-shutdown.md` |
| 04 | `research/04-evict-oldest-as-a-queue-policy.md` |
| 05 | `research/05-one-shared-queue-bound-with-guaranteed-per-table-capacity.md` |
| 06 | `research/06-transactional-client-blocks.md` |
| 07 | `research/07-diagnostics-tables.md` |
| 08 | `research/08-fork-and-multi-process-support.md` |
| 10 | `research/10-snapshot-capture.md` |
| 12 | `research/12-hand-over-confirmation-and-purge.md` |
| 13 | `research/13-store-failure-and-data-writer-death.md` |
| 14 | `research/14-a-library-logging-its-own-failures.md` |
| 15 | `research/15-table-definitions-over-time.md` |
| 16 | `research/16-client-shape-and-failure-posture.md` |
| 17 | `research/17-platform-facts.md` |
| 19 | `research/19-a-second-strict-fake-core.md` |
| 21 | `research/21-what-makes-a-declaration-valid.md` |
| 22 | `research/22-a-client-handle-shared-between-threads-or-tasks.md` |
| 23 | `research/23-a-declaration-refused-during-a-run.md` |
| 24 | `research/24-names-for-core-and-confluence.md` |
| 27 | `research/27-a-bundled-duckdb-isolated-from-the-hosts.md` |
| 28 | `research/28-how-other-languages-reach-a-rust-core.md` |
| 29 | `research/29-columnar-compression-of-time-series-tables.md` |
| 30 | `research/30-an-ordered-key-path-in-place-of-a-single-tenant.md` |
| 31 | `research/31-how-an-application-and-its-components-identify-themselves.md` |
| 32 | `research/32-how-third-party-libraries-declare-tables.md` |
| 33 | `research/33-how-each-client-could-hold-a-handle-to-its-thread-or-task.md` |
| 34 | `research/34-duckdb-as-the-local-store.md` |
| 35 | `research/35-sqlite-as-the-local-store.md` |
| 36 | `research/36-a-plain-file-as-the-local-store.md` |
| 37 | `research/37-apache-arrow-as-the-local-store.md` |
| 39 | `research/39-comparing-the-storage-candidates.md` |
| 44 | `research/44-the-file-layouts-types-and-constraints.md` |
| 45 | `research/45-the-layouts-write-path-and-repeat-checks.md` |

A research file opens with the ticket it belongs to, the dates the sources were read and who authorised the web research. It then gives one section per comparable with the fields above, a section for the comparables that chose otherwise, and last what the findings bear on in the specification. That last section reports. It decides nothing.

## Leanings, not decisions

- **Host.** The most common host is an ephemeral cloud environment such as a Kubernetes worker pod. Google's GKE was named as an example.
- **Collection.** It leaned towards a pull. On 2026-12-01 the maintainer decided a push (ticket 20); the form is open question 15.
- **Storage engine.** DuckDB was named once as a possibility: "There can be only one writer process, Especially if we go with DuckDB." The local databases' on-disk format is undecided and is not yet an entry on any register. Ticket 39 puts the engine and the format to the maintainer.
- **What is transmitted.** "TBD on if the collector actually receives the files as they are represented on the disk or if there's some intermediary format. Transmission and local storage are different concerns. It may or may not end up being the same, but we'd like to keep our options open, probably."
- **Namespaces.** "Currently, name only. Leave an open question to explore further along the proposed dimension as well as others." The proposed dimension was atomic publishing per namespace, which happens downstream. On 2026-12-04 the maintainer decided (ticket 26) that every table belongs to exactly one namespace, which its declaration names, with no default; what a namespace promises beyond a name is still open question 9.
- **Who declares tables.** On 2026-12-04 the maintainer answered
  (ticket 26) that third-party libraries, as well as the host
  application's own code, are expected to declare tables.
- **A keyed value's time.** Record a "last_seen" timestamp instead of a lifetime; the name "can be called somethings else, maybe something more standard". Time-to-live belongs to the final data store. "Tombstones, in practice are too complex to get correct."

## Where a choice was delegated

The maintainer did not pick the failure posture. Asked which calls may fail loudly, they answered: "Whatever option is most idiomatic while also within those boundaries, what's considered idiomatic, normal, and acceptable, whatever will allow for the most, the best developer experience and the best operator experience." The posture in the specification (declaring a table and establish may fail loudly; opening a client handle and every write never fail and never block) was chosen by the agent as the usual posture of observability libraries, and the maintainer approved the plan that stated it. No survey was run to show that it is usual. Ticket 16 researches it. Since 2026-12-04 (ticket 26), two parts are no longer left to that delegation: whether a declaration refused during a run should fail loudly is open question 36, and that a write through a closed handle raises in the Python client is settled (not yet modelled) in open question 37.

## Deliberately without a proposal ticket

No ticket proposes or recommends an answer to these. Where one of tickets 12 to 17 is named, it researches the why behind the evidence that bears on the question, and leaves the question as open as it found it.

- **A bounded retry before a failed batch is dropped.** It is open question 12. The evidence under "Failed stores" below bears on it, and ticket 13 researches that evidence. Decided on 2026-12-01 in ticket 20: a failed store drops its batch at once, with no retry.
- **A declared table version or definition hash, and stable column ids.** It is open question 13. The evidence under "Changed definitions" bears on it, and ticket 15 researches that evidence. On 2026-12-01, in ticket 20, columns were decided to carry no ids; a version or hash is still open question 13.
- **Whether a dead data writer is restarted.** It is open question 14. The evidence under "Background worker death" bears on it, and ticket 13 researches that evidence. The maintainer asked for that survey and has not chosen. Decided on 2026-12-01 in ticket 20: it stays stopped for the rest of the run, for the MVP, to be reassessed after it.
- **What bounds the local databases when no collection happens.** It is open question 8, left undecided with no note. Tickets 12 and 17 research evidence that bears on it: what pull sources retain, and what a full disk does to a pod. On 2026-12-01, in ticket 20, a size bound was settled, at which the oldest unconfirmed rows go first; the size and how it is configured are still open question 8.
- **Building the MVP.** The specification authorises no code, and the repository forbids choosing a design without a decision record. Ticket 42 drafts that record; planning the build comes after it.

## Evidence gathered during the elicitation

Surveys of official documentation and source code, run from 2026-11-15 to 2026-11-17. "Unverified" marks what no primary source confirmed. The sources were not recorded link by link, so check a finding again before building on it.

This section records what each system does. It mostly does not record why, so by the rule under "Citing a comparable" nothing here justifies a proposal yet. Each survey has a ticket that checks the what again and captures the why. No ticket edits this section: the findings go in the ticket's research file.

| Survey below | Ticket | Research file |
| --- | --- | --- |
| OTel Arrow posts | 17 | `research/17-platform-facts.md` |
| When buffered data may be deleted | 12 | `research/12-hand-over-confirmation-and-purge.md` |
| Failed stores | 13 | `research/13-store-failure-and-data-writer-death.md` |
| Library self-logging | 14 | `research/14-a-library-logging-its-own-failures.md` |
| Reserving disk space | 17 | `research/17-platform-facts.md` |
| Changed definitions | 15 | `research/15-table-definitions-over-time.md` |
| Background worker death | 13 | `research/13-store-failure-and-data-writer-death.md` |
| Late declaration | 15 | `research/15-table-definitions-over-time.md` |

Two things the specification leans on had no survey at all and so have no entry below: the shape of the client (a confluence, establish and a client handle) and its failure posture. Ticket 16 researches both. The one-writer rule of DuckDB, named under "Leanings, not decisions", was never checked either; ticket 17 does that.

- **OTel Arrow posts (2024, 2025, 2026).** Arrow there is a wire and in-pipeline format. None covers on-disk storage, durability, shutdown or schema evolution. Useful signals only: bounded channels and memory, overload made visible, larger batches compress better. They do not settle the local database format.
- **When buffered data may be deleted.**
  - Durable local buffers wait for the downstream side before deleting, and also delete without it: on a failure, at once or once retries run out (the OpenTelemetry Collector, Fluent Bit); on any finalization, a failure or a drop included (Vector); and at a size or time bound (Fluent Bit, the Prometheus agent, PostgreSQL slots). What counts as confirmation varies: an intermediate queue's write (Filebeat with a disk queue, Vector's source acknowledgement), and drops counted as acknowledged (Filebeat, Vector).
  - The OpenTelemetry SDK's batch processor drops a failed batch after the exporter's retries; OTLP accepts the duplicates retries cause, and defines no way to recognise them.
  - A Prometheus client holds current values only, with no rows waiting for collection; the server deletes by time or size. Kafka retains by time or size, and `DeleteRecords` deletes below an offset its caller supplies.
  - Documented ways to recognise a repeat include a producer identity with a sequence number (Kafka, Pulsar), an id the sender assigns to each message (NATS, SQS FIFO, Azure Service Bus, Elasticsearch), content (Elasticsearch time series, Prometheus), and a position in the sender's log that the receiver may record (PostgreSQL). The run id and position in the specification are an id the sender assigns to each row. Kafka's idempotent producer informs them, since it answers the same failure, a retry after a lost acknowledgement; its broker-assigned producer id, its continuity check and its bounded broker memory do not transfer. Kafka's consumer offset informs the position a collector confirms: one integer stands for what has been received, which Kafka's design ties to one consumer per partition in a group.
  - Asynchronous purges after what each counts as confirmation are documented by Vector, the libbeat disk queue, Filebeat's `delete.enabled`, Pulsar, PostgreSQL and Kafka Streams.
- **Failed stores.** In-process libraries that run a background worker keep it running after a failed batch. Most of those that export over a network retry first, within a time limit (the OpenTelemetry exporters) or a count (ddtrace), and then drop; those that fail at a write to a local file or disk do not retry it, and most drop it (CPython's file handlers, tracing-appender, Logback's file appender, Log4j 2), though Logback's plain stream appender stops itself. Pipeline agents retry, then drop: Fluent Bit once by default; the OTel Collector while another attempt can start within 5 minutes of a batch's first, and refuses new data when its queue is full; Prometheus remote-write without limit, losing what its write-ahead log has truncated. See `research/13-store-failure-and-data-writer-death.md`.
- **Library self-logging.** The elicitation's survey described this as common practice; ticket 14 found it is not. The basis is stated beside StandardFacade and OnsetThenTotal in the specification. What the survey listed: the standard logging facade, a library-named logger, no handlers installed, WARNING for dropped data, a stable name per kind of event, the first occurrence logged at once, then throttled.
  - ddtrace: one record per call site per 60 s, with "[N skipped]".
  - OTel Java: 5 per minute, then 1.
  - OTel Python: identical repeats suppressed within 20 s.
  - Linux kernel: 10 per 5 s, then "N callbacks suppressed".
  - OTel Rust: onset once, total at shutdown. The maintainer adopted this rule and extended it to all six kinds (ticket 18).
  - Separate periodic summary logs are uncommon.
- **Reserving disk space.** Possible, with conditions.
  - Linux `fallocate` guarantees later writes into the range "will not fail because of lack of disk space".
  - A file created in the container or on an `emptyDir` is overwritten in place on the node's disk.
  - It does not hold on copy-on-write filesystems: ZFS, btrfs, reflinked XFS, APFS.
  - It never prevents the kubelet evicting a pod over its ephemeral-storage limit. A full disk on Kubernetes usually shows up as an eviction, not a failed write, so reserved space helps when a neighbour fills the node and not when the pod itself is over its limit.
  - Unverified: that GKE node disks are ext4; network and FUSE volumes.
- **Changed definitions.**
  - OpenTelemetry and Prometheus check nothing across processes and keep conflicting versions side by side downstream. The maintainer chose this for the MVP.
  - Snowplow and OTel's schema URL add a declared version validated downstream, with bad data quarantined.
  - Only Confluent Schema Registry blocks a producer at write time, and it needs an always-available service.
  - The cheapest upgrade: a declared version or definition hash, and column ids that are never reused.
- **Background worker death** (source of seven libraries).
  - None restarts a worker a limited number of times.
  - The usual pattern catches failures around handling one batch, logs, drops the batch and keeps looping. Anything escaping that guard kills the worker for the life of the process: OTel Python, Java and Rust, tracing-appender, CPython's QueueListener, ddtrace.
  - Only sentry-python restarts a dead worker: lazily, on the next submit, with no limit.
  - The Rust libraries read do not contain panics.
- **Late declaration** (the agent's own knowledge, not re-checked). Declaring at any time is normal for telemetry libraries: Prometheus clients, OpenTelemetry instruments. Frameworks that own a schema fix definitions at start-up.

## Worked hand-over examples

The maintainer confirmed the hand-over's contents field by field and asked for examples. These three were read back to them.

A keyed value replaced before collection:

```text
run 0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17, last_position 5

ops.request_log   time series, tenant-scoped   (path text, status integer, ms float?)
ops.job_state     keyed state, tenant-scoped   key (job)   (job integer, status text)

position  table            observed_time  tenant          values
1         ops.request_log  10:00:00.10    acme            /a, 200, 12.5
2         ops.request_log  10:00:00.31    <unattributed>  /b, 500, (absent)
5         ops.job_state    10:00:01.02    acme            7, done

Positions 3 and 4 were earlier values for job 7 and are not sent: 5 replaced them.
The collector answers "have up to 5"; rows 1, 2 and 5 may then be purged.
```

A gap from a failed store, and a tenant-free table:

```text
run 0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17, last_position 6

ops.build_info    time series, tenant-free     (version text, commit text?)
ops.request_log   time series, tenant-scoped   (path text, status integer, ms float?)

position  table            observed_time  tenant   values
1         ops.build_info   09:59:58.00    (none)   1.4.2, (absent)
2         ops.request_log  10:00:00.10    acme     /a, 200, 12.5
5         ops.request_log  10:00:00.52    acme     /c, 200, 3.1
6         ops.request_log  10:00:00.60    globex   /d, 404, 1.0

Positions 3 and 4 were in a batch whose store failed. They are lost, counted
under lost.store_failed for ops.request_log, and never sent.
```

The stored position holding rows back, and a re-send:

```text
run 0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17, last_position 9

Rows 1 to 6 are stored. Row 7 is still queued. Rows 8 and 9 are stored.
This hand-over carries rows 1 to 6 only: the stored position is 6, because 7 is waiting.
The collector answers "have up to 4". The next hand-over re-sends 5 and 6 with the
same positions. Once 7 is stored or lost it adds 8 and 9, and 7 as well if it
was stored. A lost row is counted and never sent.
```

The third example is where open question 25 comes from. The collector sees `last_position` 9 and rows up to 6, and cannot tell rows still waiting from rows lost, because the confirmed hand-over carries no stored position.

## Three scenarios traced through the specification

Rule names are the specification's at the time of writing.

1. **Tenant A writes two rows, a collection confirms them, they are purged.**
   - `OpenClientHandle` with tenant A, then `AcceptRow` twice: positions 1 and 2, attributed to A, `accepted` 2.
   - `TakeBatch`, then `StoreBatch` and `StoreRow` twice: `stored` 2, stored position 2.
   - The hand-over offers both rows. `ConfirmPosition` with 2, then `PurgeRow` twice: `purged` 2.
2. **A burst fills one queue, another table is unaffected, one store fails.** Capacity is 3.
   - Three writes to table one are accepted (positions 1 to 3). Two more hit `RefuseRowWhenQueueFull`: `rejected.queue_full` 2, one onset log record.
   - A write to table two is accepted (position 4), because it has its own queue.
   - `TakeBatch` on rows 1 to 3, then `FailBatch`: the data writer is `failing`, `lost.store_failed` 3, one onset log record.
   - `TakeBatch` on row 4, then `StoreBatchAndRecover`: the data writer is `running`, table two `stored` 1.
   - The diagnostics snapshot shows five losses, each in one counter: 2 and 3.
3. **No establish, and a fork.**
   - With no establish, each write hits `DiscardWriteWithoutRun`: `discarded.not_established` goes up, no row exists, no tenant is attributed.
   - When an established parent forks, `ForkCopiesConfluence` gives the child its own copy with the declarations and open handles, and no run.
   - The child's writes are counted on its own copy. Its `HostEstablishes` with the production reporter fails the `is_inherited` and `fork_child` guards: loud, no run.

## What was not verified when the specification landed

- The checker is lenient, so the specification's meaning was reviewed by eye and in a second review pass, not proved by the gate.
- The comparison against the alliumpy checker was not independent: it is the same version, 3.6.1, as the pinned binary, and agreed with it.
- The checker's quirks at 3.6.1 are recorded on the handbook page on working with the specifications.
