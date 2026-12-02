# 20: Decide the researched open questions

**Status:** handed back on 2026-12-01: the maintainer's answers recorded and carried into the specification; pushed and opened as pull request #17 at the maintainer's request, then reviewed a third time, by Antigravity, with the fixes the maintainer chose pushed to it

**Blocked by:** tickets 12, 13, 15, 16 and 19, whose findings are put.

**What to build:** The maintainer decides, or knowingly leaves open, the open questions in the specification that tickets 12, 13, 15, 16 and 19 researched, and the specification carries what is decided. Those tickets handed back findings and recommended no answer. This ticket puts each question to the maintainer with what the research found, records the answers verbatim in its hand-back, and carries them into `docs/specs/transect-client.allium`. The specification stays a proposal: this ticket adds no code, no type, no dependency and no decision record, and it closes no open question the maintainer has not answered.

Open questions are named by their number and gist at `2c42ce1`. Numbers shift when a question is removed, so trust the gist.

What the specification proposes today, set by set. Check each against the specification before relying on it:

- **Set a, store failure and data writer death (ticket 13).**
  - 12, a bounded retry before a failed batch is dropped (`:1449`). Until decided, a failed store drops its batch at once (`FailBatch`, `:824`).
  - 14, whether a dead data writer stays stopped or is restarted (`:1451`). Settled: a failure handling one batch costs only that batch. Until decided, it stays stopped for the rest of the run (`DataWriterDiesUnexpectedly`, `:855`).
  - 30, whether writes are still accepted after the data writer has died (`:1466`). It may depend on 14, and records the maintainer's leaning. Until decided, rows are accepted until their queues fill.
  - 26, the end of establish and the batch in hand (`:1462`), where an answer to 12 or 14 bears on it. Its settled parts are not reopened.
  - The guidance on panics in `surface Storing` (`:1250`).
- **Set b, hand-over, confirmation and purge (ticket 12).**
  - 7, which collector confirms when more than one reads an instance (`:1445`).
  - 8, what bounds the local databases when no collection happens (`:1446`). Settled: they are bounded, and anything removed uncollected is counted.
  - 15, whether the hand-over is a push or a pull, and its form (`:1452`).
  - 25, whether a hand-over also carries the stored position (`:1461`).
- **Set c, table definitions over time (ticket 15).**
  - 13, a declared version or definition hash, and stable column ids (`:1450`).
  - 20, what makes a declaration valid (`:1456`).
  - `NothingAcrossRuns` (`:1124`) is not part of this set: ticket 15's question 1 was answered "Decide with open Q6", and open question 6 is outside this ticket.
- **Set d, client shape and failure posture (ticket 16).**
  - 18, whether confluence, establish and core are the final names (`:1455`).
  - 27, one client handle from several threads or tasks (`:1463`). Its own text asks for a search of prior art, and a comparison of what Rust and Python users expect, before it is decided.
- **Set e, a second, strict fake core (ticket 19).**
  - Whether the client offers a strict fake beside today's, and in what form. The specification says nothing of one.
  - 23, a fake core on a confluence a forked child inherited (`:1459`). Until decided, it is refused (`EstablishFakeCore`, `:501`).
  - 24, a write naming a table declared against another confluence (`:1460`). Until decided, it has no outcome.

What the research found, and where. Each file's section "What the findings bear on" reports and decides nothing, and its verdicts are findings, not decisions:

- **Set a:** `research/13-store-failure-and-data-writer-death.md`, "Verdict on drop-and-carry-on" and "What the findings bear on in the specification" (open questions 12 and 14, and the guidance on panics), with its proposed wording. Ticket 13's hand-back asks the maintainer what "drops its batch" in its verdict box covers. `research/16-client-shape-and-failure-posture.md`, S1 to S7, G1 to G7, D1 and D3, bears on 14.
- **Set b:** `research/12-hand-over-confirmation-and-purge.md`, "Verdicts", "Corrections to the survey in `CONTEXT.md`" and "What the findings bear on in the specification". `research/17-platform-facts.md`, "What the findings bear on", bears on 8.
- **Set c:** `research/15-table-definitions-over-time.md`, "What the findings bear on in the specification". It did not survey question 20.
- **Set d:** `research/16-client-shape-and-failure-posture.md`, N1 to N3 and "What the findings bear on". It gives facts about the three names and proposes none, and it covers neither asyncio tasks nor the comparison question 27 asks for.
- **Set e:** `research/19-a-second-strict-fake-core.md`, from "What "strict" could cover, case by case" to the end, with the six forms F1 to F6.

The work, in this order: set a, then b, c, d and e. For each set:

- Read the research file's sections above again before drafting a question.
- Put the questions with `AskUserQuestion`, at most four to a dialog. A question whose answer depends on another's is put in a later dialog: 14 before 30, and 15 before 7 and 25. Each question stands on its own, with the finding it rests on in its text. Each option comes from what the research reports comparables do, or is "Leave it open", in the same place every time. Each option's preview holds the exact text it would leave in the specification, and its description says which comparables justify it, with a stated reason that fits, and which only inform. No option is marked as recommended.
- Record each answer in the hand-back, verbatim, under the question put.
- Carry each answer into the specification with the `tend` skill. Remove or narrow the open question, and state the decision where its rule or comment sits. Keep "Until decided" for what is left open. A decision that the rules do not model yet is recorded as "Settled" in its open question with a statement that the rules do not model it, as open question 26 does. Mark anything the agent filled in "Derived". Removing a question also fixes every comment that cites it by number.
- Run `just check-specs`, `just analyse-specs` and `just check-docs`, and commit the set.

Beside the sets:

- **Status lines.** Tickets 12 to 16 still read `**Status:** ready-for-agent`, though each was handed back and merged. The maintainer asked for them to be corrected on this branch, in ticket 17's form.
- **Ticket 15's case for ticket 16.** Ticket 15's question 2 was answered "Hand it to ticket 16": whether declaring should fail loudly for a table declared during a run. Ticket 16 ran in parallel from the same base and never gained the case. Check that, report it, and put to the maintainer what becomes of it (set d).
- **Text that restates what is decided.** `docs/how-to/work-with-the-specs.md` states the number of open questions, and `docs/project/glossary.md` defines the three names of question 18: update them in the same change. `CONTEXT.md` restates several of these questions (`:76`, `:90` to `:93`, `:200`) and records surveys that tickets 12 and 13 proposed corrected wording for. A ticket does not edit `CONTEXT.md`: put to the maintainer what becomes of each, and edit it only as they choose, in a commit of its own.
- **The register.** If an answer would close an entry on `docs/project/open-decisions.md`, stop and ask: a decision record closes an entry, and this ticket writes none.

The rules:

- Nothing open is closed without the maintainer's answer, and the agent answers no question for them.
- A comparable justifies, and the text says "because", only where a research file's own verdict is that its stated reason fits this client. Where the fit rests on an Inferred step, the text says "informs". The maintainer chose this strict reading in ticket 15.
- No code, no type, no trait, no dependency and no decision record.

**Research file:** none. This ticket cites no system beyond what the research files above record. Cite those files for every claim about another system.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at one key moment: before hand-back, once every set is carried. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Use Codex with `gpt-6-astra`, one reviewer per lens, up to two rounds. Questions to put to the reviewers:

1. Does every change to the specification match an answer recorded in the hand-back, and is anything the agent filled in marked "Derived"?
2. Is any open question closed, narrowed or reworded without an answer that says so, and does each "Until decided" clause keep exactly what the specification did before?
3. Does any text say "because" of a comparable whose fit rests on an Inferred step, or on no stated reason?
4. Is every comment that cites a removed or renumbered question, and every count or name the handbook states, still right?

- [x] Each question in sets a to e is put to the maintainer, with its finding and an option to leave it open, and each answer is recorded verbatim in the hand-back
- [x] The specification carries each answer, and nothing the maintainer did not answer is closed or changed
- [x] "Because" stands only on a stated reason that fits; the rest says "informs"
- [x] Every comment citing a removed question, the handbook's count of open questions and the glossary are updated in the same change
- [x] Tickets 12 to 16 carry a correct status line
- [x] Ticket 15's case for ticket 16 is checked, reported and put to the maintainer
- [x] `CONTEXT.md` is changed only as the maintainer chose
- [x] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [x] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added

## Hand-back

### The maintainer's answers

Each question was put with `AskUserQuestion`. Each is recorded here as the question put, the option chosen with its text, and any note the maintainer added, verbatim. The previews, which held the exact text each option would leave, are summarised under "What changed".

#### Set a: store failure and data writer death (ticket 13), 2026-12-01

Dialog 1, three questions.

1. **Ticket 13's verdict box.** "Ticket 13 judged "a failed store drops its batch and the data writer carries on": it rests on "a stated why that does not transfer". Carrying on has two stated reasons that fit (sentry-python #7186, OpenTelemetry .NET's resend thread). Dropping at once has stated reasons only about a remote server, a handler hanging its thread, or retrying without limit. The verdict read "drops its batch" as "at once, with no retry". Its triage asked you: did the verdict box mean that, or only "dropped rather than held", with the timing left to open question 12?"
   - **Answer:** "At once, no retry". The option read: "The research file's reading. Ticket 13's verdict stands as written. The specification does not change because of this answer."
   - The other options were "Dropped, not held" and "Leave it open".
2. **Open question 12.** "Open question 12: should a bounded retry come before a failed batch is dropped? Until decided, a failed store drops its batch at once. Research 13: of the libraries that fail at a write to a local file or disk, none retries it (CPython's file handlers, tracing-appender, Logback, Log4j 2, OpenTelemetry .NET's disk buffer, the Collector's persistent queue), and most state no reason. Most that export over a network retry within a bound first, for reasons about transient network failure. No stated reason that transfers chooses either way. Its reading (Inferred): the data writer holds one batch at a time, so a retry holds back every queue while it lasts. What do you decide?"
   - **Answer:** "Drop at once". The option read: "Decides today's interim. Informs: the local-write comparables, which do not retry, mostly with no stated reason; CPython's maintainer's objection to an unlimited retry transfers only as a stalled data writer. No comparable justifies it."
   - The other options were "Bounded retry first" and "Leave it open".
3. **Open question 14.** "Open question 14: does a data writer that has died stay stopped, or is it restarted? Settled: a failure handling one batch costs only that batch. Until decided, it stays stopped for the rest of the run; open question 30 (writes after the death) may depend on this. Research 13: of seven libraries read, none restarts a dead worker with a limit, and none states why it leaves one dead; field reports were answered with a wider guard or a fix. sentry-python restarts on the next submit, with no limit, by a check written for fork. Erlang/OTP and Akka restart with a limit, in runtimes built for it; OTP's reason for a limit is to stop a process that "repeatedly dies for the same reason". What do you decide?"
   - **Answer:** "Stays stopped". The option read: "Decides today's interim. Informs: the seven libraries, none of which states a reason. No comparable justifies it. Open question 30 then drops its sentence on depending on 14."
   - **Note:** "For the MVP, let's go with this option for now because it is likely the more simple option and the option that is likely to cause the least harm to consumers. Later, after the MVP, we should reassess."
   - The other options were "Restart, with a limit", "Restart, no limit" and "Leave it open".

Dialog 2, three questions, put after dialog 1 because open question 30 depends on 14.

4. **Open question 30.** "Open question 30: you have just decided that a dead data writer stays stopped for the rest of the run (open question 14). While it does, are writes still accepted into their queues, where nothing will store them, or discarded at once? Until decided, rows are accepted until their queues fill, then refused as queue-full. Your leaning, quoted in the question: "if we're not going to restart the writer and we're just going to hold that data in memory, that's probably unacceptable." Research 13, each Inferred from the code with no stated reason: OpenTelemetry Python and Java keep queuing until full; OpenTelemetry Rust and tracing-appender (lossy mode) drop each later item at once, and tracing-appender counts it. What do you decide?"
   - **Answer:** "Discard at once". The option read: "Settles that once the data writer has died, a write is discarded at once and counted, not queued. Which counter counts it, and what becomes of rows already queued, stay open, and the rules do not model the discard yet. Informs: OpenTelemetry Rust and tracing-appender, no stated reason. No comparable justifies it."
   - The other options were "Accept until full" and "Leave it open".
5. **The note on open question 14.** "On open question 14 you chose "Stays stopped" with the note: "For the MVP, let's go with this option for now because it is likely the more simple option and the option that is likely to cause the least harm to consumers. Later, after the MVP, we should reassess." The preview you approved held no reason and no reassessment. Where should your note go?"
   - **Answer:** "Comment, your words". The option read: "The comment above DataWriterDiesUnexpectedly states the decision as yours for the MVP, quotes your reason, and says it is to be reassessed after the MVP. The reason is yours, not a comparable's, so no comparable is cited for it."
   - The other option was "Hand-back only".
6. **Ticket 13's proposed wording.** "Ticket 13 proposed basis wording for the specification, never applied: a comment for FailBatch (comparables inform dropping and carrying on), three sentences for DataWriterDiesUnexpectedly (no library read restarts a dead worker or says why), and an addition to the Rust panic guidance (only an unwinding panic can be contained; no comparable read contains one). Each changes only the stated basis, not behaviour. Adapted to your answers, should it be applied?"
   - **Answer:** "Apply, adapted". The option read: "All three go in. The two that named an open question now say the matter is decided. The death comment ends "The decision does not rest on these libraries", since your answer gave your own reason. Everything else is ticket 13's text."
   - The other options were "Panic guidance only" and "Leave it".

Open question 26 was not put: none of these answers bears on the end of establish, since no retry is under way at the end and a dead data writer is not restarted.

#### Set b: hand-over, confirmation and purge (ticket 12), 2026-12-01

Dialog 1, three questions. Open question 15 came first because open questions 7 and 25 read differently under a push and a pull.

7. **Open question 15.** "Open question 15: is the hand-over a push or a pull, and in what form? The specification models it neutrally (the collector is shown the offered rows and confirms a position), and CONTEXT.md records your leaning toward a pull. Research 12, with no verdict on this question: pull comparables are the Prometheus client (which holds no rows), Kafka consumers, SQS and Pub/Sub, whose exactly-once delivery is pull-only because a push subscriber cannot know its acknowledgement arrived; push comparables are Filebeat, the OpenTelemetry Collector, Vector, Fluent Bit and OTLP; PostgreSQL's receiver opens a stream and the server streams on it. Kafka's handbook rejected a producer keeping a local log for brokers to pull, for its own target of thousands of producers. What do you decide?"
   - **Answer:** "Push". The option read: "Settles that the client pushes to the collector. The form stays open. No rule changes. Informs: Filebeat, the Collector, Vector, Fluent Bit and OTLP, each a pipeline or exporter. No comparable justifies it."
   - The other options were "Pull" and "Leave it open".
8. **Open question 8, what bounds.** "Open question 8, first part: what bounds the local databases when no collection happens? Settled already: they are bounded, and anything removed uncollected is counted. Until decided, no rule removes a stored row that has not been confirmed. Research 12: every durable comparable can be bounded, by size (Fluent Bit, PostgreSQL's slot limit, Kafka, the Collector's queue), by age (the Prometheus agent's WAL cut-off, Kafka) or both (Kafka). Its stated reasons for having a bound are the host's disk (Fluent Bit #2408, PostgreSQL c655077), which research 12 says fits a client that must never harm its host; none states why size or age. Research 17: the platform also bounds a pod from outside (eviction over an ephemeral-storage limit), which says nothing of the client's own bound. What bounds them?"
   - **Answer:** "Size". The option read: "Settles a bound on the size of the local databases. Its value, unit and configuration stay open. Informs: Fluent Bit, PostgreSQL, the Collector; their reason for a bound is already settled, and none states why size."
   - The other options were "Age", "Size and age" and "Leave it open".
9. **Open question 8, what is lost.** "Open question 8, second part: what is lost when the bound is reached? Research 12: some comparables remove the oldest data (Fluent Bit, oldest first within an input; PostgreSQL invalidates the slot that overran; Kafka and the Prometheus agent drop what retention passed); others refuse or block the newest (the OpenTelemetry Collector rejects new data at its queue size; Vector blocks by default or drops the newest; Filebeat's disk queue pauses or discards). Fluent Bit documents the oldest going "to make room for new data", which says what, not why; no source read states why oldest or newest. A write here never blocks, so blocking is not offered. What goes at the bound?"
   - **Answer:** "Oldest first". The option read: "Settles that at the bound the oldest stored rows not yet confirmed are removed first, and counted. Informs: Fluent Bit, PostgreSQL, Kafka, the Prometheus agent; no stated reason."
   - The other options were "Newest refused" and "Leave it open".

Dialog 2, three questions, after the answer on open question 15.

10. **Open question 7.** "Open question 7: which collector confirms positions when more than one reads an instance? You have just decided the client pushes the hand-over. Today one confirmed position per run stands for what has been collected. Research 12, with no verdict on this question: a single confirmed integer is kept for one reader at a time (a Kafka consumer group, one consumer per partition; a PostgreSQL slot, one receiver); where several readers each need the data, each keeps its own position and deletion waits for all (Pulsar trims below the slowest cursor; NATS interest streams; PostgreSQL keeps WAL until no slot needs it). OTLP's maintainer objected to a request id because load-balanced collectors would have to coordinate to share it. What do you decide?"
    - **Answer:** "One collector". The option read: "Settles that a run hands over to one collector, which alone confirms. No rule changes: there is one confirmed position. Informs: Kafka's consumer offset and PostgreSQL's slot, each one reader. No comparable justifies it."
    - The other options were "Each its own" and "Leave it open".
11. **Open question 25.** "Open question 25: should a hand-over also carry the stored position? Without it, a collector given last_position 9 and rows up to 6 cannot tell rows still waiting to be stored from rows lost, and a confirmation above the stored position is refused. Until decided, a hand-over carries only the run id and last_position once per run, as you confirmed. Research 12, informing only (what these marks mean was not compared with the stored position): Kafka's fetch response carries marks beside the records (high watermark, last stable offset, log start offset); PostgreSQL's stream carries the current end of WAL and keeps two positions per slot; Vector's ledger keeps a reader and a writer position. What do you decide?"
    - **Answer:** "Leave it open". The option read: "Nothing is decided. The question and its interim stay as they are."
    - The other options were "Carry it" and "Do not carry it".
12. **Open question 17.** "Open question 17 asks: "Must the one-process rule hold per container if collection is a pull?" You have just decided the hand-over is a push, so its condition no longer holds. Research 17 found DuckDB's one-writer rule is per file and per process, and that its bearing on 17 was about a pull that reads the files from another process. The Excludes header cites it with open question 1 for "More than one process per instance, and fork support". What becomes of it?"
    - **Answer:** "Drop the condition". The option read: "The question stays, without its premise: whether the one-process rule must hold per container."
    - The other options were "Remove it" and "Leave it as is".

Ticket 12's proposed wording is for `CONTEXT.md` only; it is put with the other `CONTEXT.md` questions below.

#### Set c: table definitions over time (ticket 15), 2026-12-01

One dialog, three questions. `NothingAcrossRuns` was not put: ticket 15's question 1 was answered "Decide with open Q6", and open question 6 is outside this ticket.

13. **Open question 13, a version or a hash.** "Open question 13, first part: should a declaration carry a declared version or a definition hash? Today it carries neither, and the hand-over already carries each run's full definition (names, kinds, columns and types) beside the rows. Research 15, with no verdict on this question: Snowplow ties a version to each payload so data stays readable later, at the cost of validation downstream; OpenTelemetry's schema URL versions shared conventions for translation, not validation; Avro's author suggested a schema hash per stored entry where many versions share one store, and a fingerprint needs a store of schemas to resolve it. Whether a later run at the same location would use one depends on open question 6, by the researcher's reading only. What do you decide?"
    - **Answer:** "Leave it open". The option read: "Nothing is decided about a version or a hash."
    - The other options were "Neither", "A version" and "A hash".
14. **Open question 13, column ids.** "Open question 13, second part: should columns carry stable ids that are never reused? Today a column is known by its name. Research 15: Iceberg gives each column an id never handed out again, so adding a column never reads another's values and dropping one changes no other, without rewriting files; Protocol Buffers forbids reusing a number because its wire format cannot tell two definitions apart; Delta added column mapping for rename and drop without rewrites. Each is a format read under several definitions over time, or a wire format without names. Avro states why it has none: both schemas are present, so differences resolve by name. No verdict on this question. What do you decide?"
    - **Answer:** "No ids". The option read: "Decides today's behaviour: a column is known by its name. Informs: Avro's stated reason, resolving by name when both definitions are present, as the hand-over carries each run's definition. No comparable justifies it."
    - The other options were "Stable ids" and "Leave it open".
15. **Open question 20.** "Open question 20: what makes a declaration valid — which table, namespace and column names are allowed, which columns may form a keyed table's key and whether their order matters, and what happens to a column name that collides with a field the client adds? Until decided, only a declaration that omits the tenant scope or conflicts with an earlier one is refused, and a key is compared as written, order included. Research 15 did not survey this; it found only incidental evidence (Iceberg excludes float, double and optional fields from identifier fields, stating why only for optional ones; OpenTelemetry's names are case-insensitive; Prometheus's Python client checks names against the suffixes it adds). No comparable justifies any answer. What do you decide?"
    - **Answer:** "Research first". The option read: "A follow-up ticket, written on this branch, researches validity rules in comparables, citing research 15's incidental evidence. The question and its interim stay as they are."
    - The other options were "Today's rules only" and "Leave it open".

#### Set d: client shape and failure posture (ticket 16), 2026-12-01

Dialog 1, three questions.

16. **Open question 18.** "Open question 18: are confluence, establish and core the final names? The question notes that Confluence is a well-known product and that core already names the libtransect crate here. Research 16 gives facts only and proposes no names: "Confluence" is an Atlassian trademark, Confluent, Inc. is a near name, and in distributed systems it names a property (CALM); "establish" is TCP's ESTABLISHED state and Diesel's Connection::establish, and no crate or PyPI package has that name; "core" is Rust's built-in crate, always in the extern prelude, and the *-core crate convention, and this repository calls libtransect the core. No comparable bears on a choice. What do you decide?"
    - **Answer:** "Keep all three". The option read: "The three names are final. Open question 18 is removed, and the specification and glossary stop calling them provisional."
    - **Note:** "Rename only core. You can suggest alternative names for confluence, But overall, the name is accurate, and I like it, but I'm open to alternatives."
    - The other options were "Rename confluence, core", "Rename all three" and "Leave it open". The note departs from the label, so a second dialog followed (questions 19 and 20).
17. **Open question 27.** "Open question 27: may one client handle be used from several threads or tasks at once? Its own text says: "Before deciding, search prior art, and weigh what users of the Rust client and users of the Python client would each expect." Until decided, a handle may be shared. Research 16 informs it and covers neither asyncio tasks nor that comparison: a metrics handle registered under a capture is Send + Sync and records from any thread; Python's loggers are shared between threads with no work by the caller; Clippy warns on lock guards held across .await. Research 19 found no primary source on what Rust or Python users expect of a library's fake. What do you decide?"
    - **Answer:** "Research first". The option read: "As the question asks: a follow-up ticket, written on this branch, searches prior art for asyncio tasks and Rust threads and tasks, and compares what Rust and Python users expect. The question and its interim stay as they are."
    - The other options were "Shared" and "Leave it open".
18. **Ticket 15's case for ticket 16.** "Ticket 15 asked whether declaring should fail loudly for a table declared while a run is in force, since the specification's reason ("it runs at start-up, where the developer can see it") does not cover that case. You answered "Hand it to ticket 16", but ticket 16 ran in parallel and its text never gained the case; I checked, and research 16 touches it only in passing, saying the start-up reason "does not hold" there and putting no question. Research 15 adds that OpenTelemetry reversed a loud failure at instrument creation in 2022, after it crashed hosts days after start. Today such a declaration fails loudly, like any other. This is not a decision on the posture. What becomes of the case?"
    - **Answer:** "Follow-up ticket". The option read: "A research ticket, written on this branch, takes the case up as ticket 16 would have. The specification does not change."
    - The other options were "Open question" and "Record only".

Dialog 2, two questions, on the note to question 16. The suggested names in it were the agent's, not the research's, and each option said so.

19. **Core's name.** "On open question 18 you chose "Keep all three" with the note "Rename only core. You can suggest alternative names for confluence, But overall, the name is accurate, and I like it, but I'm open to alternatives." I read that as: establish is final, core is renamed, and confluence stays unless a better name turns up. Core is what establish supplies: the production core or a fake core. Suggestions follow; they are mine, not from the research. A chosen name replaces "core" throughout the specification (Run.core, CoreKind, EstablishProductionCore, EstablishFakeCore, AcceptRowOnFakeCore, FakeCoreRecordsWrite, FakeCoreRecords and about 38 uses in comments) and in the glossary. What should core become?"
    - **Answer:** "Name it later". The option read: "Core is to be renamed; the new name stays open, and the specification keeps "core" until it is chosen."
    - **Note:** "Do some research to see if there are similar components in prior art that we could borrow names from."
    - The other options were "Backend" and "Recorder".
20. **Confluence.** "Confluence: you wrote that the name is accurate and you like it, but you are open to alternatives. Research 16: it is an Atlassian trademark, Confluent, Inc. is a near name, and in distributed systems confluence is the CALM property that outputs do not depend on the order and batching of inputs. Suggestions follow; they are mine, not from the research. What do you want for it?"
    - **Answer:** "Keep, still open". The option read: "Confluence stays, and open question 18 keeps asking whether a better name exists. The glossary keeps it marked provisional."
    - The other options were "Keep, final", "Registry" and "Catchment".

The research the note on question 19 asks for is carried as a follow-up ticket, like the other research answers here, because this ticket is not authorised to reach the web.

#### Set e: a second, strict fake core (ticket 19), 2026-12-01

One dialog, three questions. A question on the strict fake's form was to follow only if one were offered; none was.

21. **A strict fake.** "A second, strict fake core (ticket 19). You raised it in ticket 11: one fake "production-like" that never raises, and "another fake that is very strict" that raises or returns an error in place on improperly formatted or unexpected data, without a panic in Rust. Research 19 found: NeverFailsNeverBlocks has no exception for a fake, so a strict fake failing a write would need one; Python can raise through today's write, but Rust cannot without a panic or a changed return type; six forms exist (a second fallible call, the same write failing, a build-time switch, an error handler, assertions after the fact, a report at the end of the scope), and every fit is "informs"; your Prometheus comparison gives no precedent, since both clients' tests read values after the fact and neither has a strict mode. Today the specification has one fake and says nothing of another. What do you decide?"
    - **Answer:** "No strict fake". The option read: "Decides that the fake core described today is the only one: it never fails a write, and a test reads the record afterwards."
    - The other options were "Offer one", "Open question" and "Leave as is".
22. **Open question 23.** "Open question 23: in a forked child, may a fake core be established on an inherited confluence? Until decided, it is refused loudly like every other establish there; a confluence the child creates for itself may have one. In ticket 11 you answered that a forked child's copy is one whose writes were "meant to be recorded", and are lost for now for want of fork support. No comparable researched covers a test fake after a fork; research 16 records that sentry-sdk and OpenTelemetry Python start a new worker in a child. Allowing it changes rules: EstablishFakeCore loses its guard, and the invariant InheritedConfluencesStayInert must narrow. What do you decide?"
    - **Answer:** "Leave it open". The option read: "Nothing is decided."
    - The other options were "Allowed" and "Refused".
23. **Open question 24.** "Open question 24: what happens to a write that names a table declared against a different confluence from its handle's? Until decided, the module gives it no outcome, and EveryWriteIsCountedOnce names it as its one exception. No research covers it; research 19 notes only that a strict fake failing on it would give it an outcome. Any outcome needs a counter, and a write never fails. What do you decide?"
    - **Answer:** "Discard, counted". The option read: "Settles that such a write is discarded and counted on the handle's confluence, like a write through a closed handle. Which counter stays open, and the rules do not model it, so the exception in EveryWriteIsCountedOnce stays until it is decided."
    - The other option was "Leave it open".

#### `CONTEXT.md`, 2026-12-01

One dialog, three questions, put after the five sets.

24. **Stale lines.** "CONTEXT.md now contradicts today's answers in five lines: the leaning toward a pull (:76, "Open question 15 is still open"), and four bullets under "Deliberately without a proposal ticket" that call open questions 12, 13, 14 and 8 undecided (:90 to :93). A ticket does not edit CONTEXT.md unless you choose it. What should happen to these lines?"
    - **Answer:** "Add dated notes". The option read: "A separate commit on this branch keeps each line and adds a dated note of what was decided, so the record of the elicitation stays as it was."
    - The other option was "Leave as is".
25. **"Failed stores".** "Ticket 13 found the "Failed stores" survey line in CONTEXT.md (:123) partly wrong: the libraries that fail at a local write do not retry, most of those that export over a network retry first, and Prometheus remote-write retries without a limit ("two hours" is what its write-ahead log keeps). It proposed corrected text, never applied. Should it replace the line?"
    - **Answer:** "Use ticket 13's text". The option read: "A separate commit replaces the line with ticket 13's proposed text, verbatim."
    - The other option was "Leave as is".
26. **"When buffered data may be deleted".** "Ticket 12 found the "When buffered data may be deleted" survey in CONTEXT.md (:116 to :122) partly wrong: durable buffers also delete without a confirmation; "the only documented way to recognise a duplicate" is wrong (sender-assigned ids, content and log positions are documented too); "nobody documents an asynchronous purge" is wrong; and Fluent Bit's and Vector's delete triggers are now verified from source. It proposed replacement text, never applied. Should it replace the bullets?"
    - **Answer:** "Use ticket 12's text". The option read: "A separate commit replaces the bullets with ticket 12's proposed text, verbatim. The "Unverified" bullet is removed, since ticket 12 verified both triggers; that removal is mine, not ticket 12's text."
    - The other option was "Leave as is".

#### After the review, 2026-12-01

One dialog, two questions: the first from the review's triage, the second the tables each new ticket said to raise.

27. **`CONTEXT.md:5`.** "A triage subagent found that CONTEXT.md:5 still says "Nothing here is a decision. The specification is a proposal, its open questions are open, and a leaning is not an answer." Its heading "Leanings, not decisions" (:73) now sits above the dated decision note at :76, and four more dated notes sit at :90 to :93. CONTEXT.md changes only as you choose. What should happen?"
    - **Answer:** "Add a dated note". The option read: "One commit on this branch appends a sentence to :5. The heading at :73 stays."
    - The other option was "Leave as is".
28. **The tables.** "Two tables don't name the tickets written on this branch. CONTEXT.md's table of research files stops at ticket 19, so it doesn't list the research files that tickets 21 to 24 will create. REVIEW.md's table of lenses names neither ticket 20 (conformance and breakage, which it used) nor tickets 21 to 24 (research: sources and reasoning). Each new ticket says to raise this with you. For ticket 19 you chose to add its rows on its own branch. What should happen here?"
    - **Answer:** "Add them on this branch". The option read: "One commit adds four rows to CONTEXT.md's table and updates REVIEW.md's two rows, as previewed. Tickets 21 to 24 then no longer need to raise it."
    - The other option was "Leave for each ticket".

#### Put again after the second review round, 2026-12-01

One dialog, two questions: the two the second round's triage judged material (below). Each restated the evidence the first text left out, in the research's words.

29. **Question 21 again.** "Put again: a review found the strict-fake question left out the case for strictness and the cost of the answer you chose. Research 19 records stated reasons for strictness in tests: pytest's "during tests, it is better not to skip over such mistakes, but propagate them to the user" and Mockito's "making the test fail fast and improve debuggability / productivity", each judged "informs". It records the cost of reading the record afterwards, which is today's fake: "the failure points at the assertion, not the write, and a test that forgets the check passes", and "What this form does not give is what the maintainer asked for, a failure in place". Against that: "Under the non-strict fake a misfit is not invisible: it is recorded with its outcome and counted, and a test can assert on the record." The obstacles still stand: NeverFailsNeverBlocks would need an exception, and Rust cannot fail today's write without a panic or a changed return type. You chose "No strict fake". With this, what do you decide?"
    - **Answer:** "No strict fake". The option read: "Your answer stands. The specification keeps "It is the only fake core: none fails a write in place, and a test reads what it recorded.""
    - The other options were "Offer one", "Open question" and "Leave as is".
30. **Question 10 again.** "Put again: a review found the question on several collectors left out a third shape research 12 records, readers that share the work: "A NATS consumer with AckAll is different: acknowledging a message acknowledges every earlier one, and for a pull consumer it covers the pending messages of all its subscribers", and "Where several readers share the work of one partition instead, Kafka's share groups acknowledge records one by one." Both are pull consumers; how they fit the push you chose was not researched (the triage's reading). The question had given only one reader with one cumulative position, and readers that each need all the data and each keep a position. You chose "One collector". With this, what do you decide?"
    - **Answer:** "One collector". The option read: "Your answer stands: a run hands over to one collector, which alone confirms; the rules do not model which collector that is."
    - The other options were "Several share work", "Each its own" and "Leave it open".

#### After the Antigravity review, 2026-12-01

Two dialogs, seven questions: the findings of the third review (below) whose fix needed the maintainer. Each option's preview held the exact text it would leave, and each question had a "Leave as is" option that recorded the finding as an open point.

31. **`EveryWriteIsCountedOnce`.** "The Antigravity review (Gemini 4 Neon) found that the guarantee EveryWriteIsCountedOnce still says open question 24 'leaves' a cross-confluence write 'without an outcome', though open question 24 now settles that the write is discarded and counted on the handle's confluence (the rules do not model it yet). Your answer kept the exception; the sentence itself was left as it was. What should the sentence say?"
    - **Answer:** "State the settled part". The option read: "The comment says what open question 24 settled and that the rules do not model it yet, as NothingWaitsAtTheEnd does for open question 26. The exception stays; no rule changes."
    - The other options were "Name the question only" and "Leave as is".
32. **`DataWriterDiesUnexpectedly`'s comment.** "The Antigravity review found the comment above DataWriterDiesUnexpectedly ambiguous: 'These rules do not model the discard: until it is decided, nothing more is stored...' can be read as saying the discard is undecided, though it is settled (what stays open in question 30 is which counter, and the rows already queued). The hand-back records these words as the preview's. Should the comment name open question 30?"
    - **Answer:** "Name the question". The option read: "'until it is decided' becomes 'until open question 30 is decided', as the comment above BeginClosing names open question 26. Nothing else in the comment changes."
    - The other option was "Leave as is".
33. **The glossary.** "The Antigravity review found the glossary's introduction imprecise: it says 'the two marked provisional may be renamed', but you settled that core is to be renamed, and only confluence may be. The sentence is not false, and it matches the specification's Vocabulary. Should the glossary say which is which?"
    - **Answer:** "Say which is which". The option read: "The introduction says core is to be renamed and confluence may be. The table rows stay as they are."
    - The other option was "Leave as is".
34. **`CONTEXT.md:44`.** "The Antigravity review found a stale line the earlier sweep of CONTEXT.md missed. Line 44, under 'Citing a comparable', still lists 'a pull' among the leanings a research ticket may cite, though you decided a push on 2026-12-01 and line 80 says so. What should happen to line 44?"
    - **Answer:** "Add a dated note". The option read: "The line is kept as written and gains a dated note, as the other stale lines did."
    - The other options were "Drop the pull" and "Leave as is".
35. **`REVIEW.md`.** "You chose to add ticket 20 to REVIEW.md's table of lenses. The Antigravity review found two other lines in REVIEW.md that still name only tickets 09 and 11: the heading at line 33 over the conformance and breakage lenses, and the precondition at line 8 about the maintainer's recorded answers. Should they name ticket 20 too?"
    - **Answer:** "Both lines". The option read: "The heading and the precondition both name ticket 20."
    - The other options were "Heading only" and "Leave as is".
36. **Tickets 03, 06, 07, 08 and 10.** "The Antigravity review found that five deferred tickets cite open questions as they stood before your decisions. Ticket 03 cites question 14 (removed) and question 15 as push-or-pull; ticket 06 cites question 12 (removed); tickets 07 and 10 give question 8 its old gist; ticket 08 cites question 7 (removed), question 17's pull condition and a pull as a leaning. Ticket 11 added dated notes to tickets 03 and 08 in a like case. What should happen to these five tickets?"
    - **Answer:** "Add dated notes". The option read: "One commit adds one dated note near the top of each of the five tickets and changes nothing else in them."
    - The other option was "Leave as is".
37. **`CONTEXT.md:97`.** "The Antigravity review found the dated note under 'What bounds the local databases' in CONTEXT.md incomplete. It ends 'the size is still open question 8', but open question 8 asks for the size bound and how it is configured. Should the note name the configuration too?"
    - **Answer:** "Name the configuration". The option read: "The note's last clause names the size and its configuration as still open."
    - The other option was "Leave as is".

#### On the form of a ticket, 2026-12-01

The maintainer asked, after the pull request was opened: "for the tickets that were added in this branch update them so that key fields are closer to the top of the file (e.g. "Blocked by", "Status"). This should also be the case going forward." One dialog followed.

38. **Where the rule is stated.** "I moved Status, Blocked by and External precondition to just under the title in tickets 20 to 24, and saved the rule to my memory. Nothing in the repository states it, so another agent (Codex, say) writing a new ticket would still copy the old order from tickets 01 to 19. Should CONTEXT.md's 'How to work a ticket' section gain a line stating the rule?"
    - **Answer:** "Add the line". The option read: "One bullet is added at the end of 'How to work a ticket' in .scratch/client-spec/CONTEXT.md. Nothing else there changes, and tickets 01 to 19 are not reordered."
    - The other option was "Memory only".

### What changed

#### Set a

- **`docs/specs/transect-client.allium`.** Comments and `open question` lines only; no rule, entity or guarantee changed.
  - `FailBatch`: its comment says the batch is dropped at once and counted, with no retry, followed by ticket 13's basis wording, from "Comparable libraries inform this" to "against retrying without limit", as previewed.
  - `DataWriterDiesUnexpectedly`: its comment says the data writer stays stopped for the rest of the run, quotes the maintainer's reason and says the choice is for the MVP and to be reassessed after it, then states open question 30's settled part and the interim the rules keep, then ticket 13's sentences on the seven libraries.
  - The `@guidance` of `surface Storing` gains ticket 13's sentences on unwinding, `panic = "abort"` and OpenTelemetry Rust's stated reason.
  - Open questions 12 and 14 are removed. Open question 30 is replaced with the previewed text: which counter counts a write discarded once the data writer has died, and what becomes of rows already queued, with the discard settled and the interim kept.
- **`docs/how-to/work-with-the-specs.md:46`**: "31 open questions" becomes "29".

**Where the text differs from the previews.** In `DataWriterDiesUnexpectedly`, ticket 13's sentences open "Comparable libraries inform staying stopped" where the preview read "inform this", and a blank comment line separates them from the decision. After the open question 30 sentences, "this" would no longer have pointed at staying stopped. The words are otherwise the preview's.

#### Set b

- **`docs/specs/transect-client.allium`.** Comments and `open question` lines only; no rule, entity, surface or guarantee changed.
  - The Excludes header: "How a hand-over is carried (open question 15); the client pushes it."
  - `surface HandOver`'s comment: the collector, to which the client pushes the hand-over, its form being open question 15.
  - `ConfirmPosition`'s comment ends "A run hands over to one collector, and only it confirms.", then says the rules do not model which collector that is. Open question 7 is removed.
  - Open question 8 now asks what the size bound is and how it is configured, and its Settled part adds that the bound is on size and that the oldest stored rows not confirmed go first, and are counted. The interim is kept: no rule removes a stored row that has not been confirmed.
  - Open question 15 now asks only for the form, with the push settled. Open question 17 loses its condition. Open question 25 is unchanged.
- **`docs/how-to/work-with-the-specs.md:46`**: "29 open questions" becomes "28".

**Where the text differs from the previews.**

- Open question 8 asks "What is the size bound on the local databases" where the preview read "What is the size bound", since the two answers had to be joined into one question; and its Settled part joins the two previewed fragments with the settled text already there.
- `PurgeRow`'s comment named open question 8 as "What bounds the local databases when no collection confirms anything". No preview covered it. It now reads "The size bound on the local databases when no collection confirms anything is open question 8", so that it does not name as open what is now settled.
- `ConfirmPosition`'s comment adds "The rules do not model which collector that is: they accept a confirmation from any collector." No preview covered it. It decides nothing: the answer said no rule changes, and a settled statement the rules do not model says so. It came from the review (breakage 1, below).

#### Set c

- **`docs/specs/transect-client.allium`.** Comments and one `open question` line only.
  - The `@guidance` of `surface Declaring` adds "Columns are known by their names, and carry no ids."
  - Open question 13 loses its column-id part: "13. Should a declaration carry a version or a definition hash?" No count changes.
  - Open question 20 is unchanged.
- **`issues/21-research-what-makes-a-declaration-valid.md`**, new, as the answer on open question 20 asked. It quotes the question and the answer, starts from research 15's incidental evidence, and delivers findings only. When written, `CONTEXT.md`'s table of research files and `REVIEW.md`'s table of lenses did not name it; both were added later, at the maintainer's choice (questions 27 and 28).

The text is the previews', except that the guidance sentence follows the existing sentence on open question 13 rather than replacing anything.

#### Set d

- **`docs/specs/transect-client.allium`.** Comments and one `open question` line only; nothing is renamed.
  - Open question 18 now reads: "What is core renamed to, and is there a better name than confluence? Settled: establish is final, and core is renamed. Confluence is a well-known product, and core already names the libtransect crate here. Until decided, this module uses confluence and core."
  - The Vocabulary's last sentence: "The names confluence and core are provisional, and establish is final (open question 18)."
  - Open question 27 and `SharedHandle` are unchanged.
- **`docs/project/glossary.md`**: Establish loses "(provisional)", and the introduction says "the two marked provisional".
- **New tickets**, each delivering findings only, each named in `CONTEXT.md`'s and `REVIEW.md`'s tables at the maintainer's choice (questions 27 and 28):
  - `issues/22-research-a-client-handle-shared-between-threads-or-tasks.md`, for open question 27 (question 17).
  - `issues/23-research-the-why-a-declaration-refused-during-a-run.md`, for ticket 15's case (question 18).
  - `issues/24-research-names-for-core-and-confluence.md`, for the note on core's name (question 19), with confluence's alternatives beside it.

**Where the text differs from the previews.** Questions 19 and 20 were previewed one at a time, and open question 18 joins them: "What is core renamed to" from question 19's preview and "is there a better name than confluence" from question 20's, with question 19's settled part and the original question's sentence on why each name is in doubt. The Vocabulary sentence joins the two the same way. Ticket 24, which no option previewed, carries the note on question 19.

#### Set e

- **`docs/specs/transect-client.allium`.** One comment and one `open question` line.
  - `EstablishFakeCore`'s comment ends "It is the only fake core: none fails a write in place, and a test reads what it recorded.", as previewed.
  - Open question 24 is replaced with the previewed text: which counter counts the write, with its discard and count on the handle's confluence settled and the interim kept. `EveryWriteIsCountedOnce` was unchanged at this point: its exception still holds until the question is decided. Its sentence was reworded later, at question 31.
  - Open question 23 is unchanged.

#### `CONTEXT.md`

Changed in its own commit, at the maintainer's choice above. `CONTEXT.md` says a ticket edits no other file in the folder, and its survey section says no ticket edits it; the maintainer's answers authorise these changes, as they did for tickets 18 and 19.

- `:90` to `:93` keep their text and gain the dated notes, as previewed. `:76` is reworded as previewed: "It leaned towards a pull. On 2026-12-01 the maintainer decided a push (ticket 20); the form is open question 15." Unlike the others, its preview put the leaning in the past tense and replaced "Open question 15 is still open.", which the push narrowed, though the option's description said each line is kept.
- The "When buffered data may be deleted" bullets are replaced, in their order, by ticket 12's four corrected bullets (under "Corrections to the survey in `CONTEXT.md`" in its research file) with its verdict-1 text in the place of the bullet on recognising a duplicate; the "Unverified" bullet is removed.
- The "Failed stores" line becomes ticket 13's proposed text, under "Proposed wording for the maintainer" in its research file.
- Both texts were copied by script from the research files, so they are verbatim.

#### After the review

- **`CONTEXT.md`**: `:5` gains "Since 2026-12-01, dated notes record what ticket 20 decided; the specification holds each decision."; the table of research files gains rows for tickets 21 to 24, as previewed.
- **`REVIEW.md`**: its rows read "Research: 01, 02, 12 to 17, 19 and 21 to 24" and "Proposals, and tickets 09, 11 and 20: 03 to 11 and 20", as previewed.
- **Tickets 21 to 24**: the sentences that said the two tables do not name them, and to raise it, now say `CONTEXT.md`'s table lists their research file. This ticket's own text above, which says `REVIEW.md` does not name it, is left as written, as ticket 19's was.

#### After the Antigravity review

- **`docs/specs/transect-client.allium`.** Two comments; no rule, entity, surface or `open question` line changed.
  - `EveryWriteIsCountedOnce`: the exception's sentence now names the write of open question 24, states what is settled there and says the rules do not model it, as previewed (question 31). The exception itself is as it was.
  - `DataWriterDiesUnexpectedly`: "until it is decided" becomes "until open question 30 is decided", as previewed (question 32).
- **`docs/project/glossary.md`**: the introduction ends "Of the two marked provisional, core is to be renamed and confluence may be.", as previewed (question 33).
- **`CONTEXT.md`**: the line on citing a leaning (`:44`) keeps its text and gains "Since 2026-12-01 a pull is no longer a leaning: the maintainer decided a push (ticket 20)."; the dated note on open question 8 ends "the size and how it is configured are still open question 8." (questions 34 and 37), as previewed.
- **`REVIEW.md`**: the precondition reads "for a proposal ticket and tickets 11 and 20", and the heading reads "The lenses for proposals and for tickets 09, 11 and 20" (question 35), as previewed.
- **Tickets 03, 06, 07, 08 and 10**: each gains one note, "Note added on 2026-12-01 by ticket 20", with the previewed text, after its title or after ticket 11's note. Nothing else in them changes (question 36).
- **Tickets 21 and 24**, corrected without a question, since each fix restores what a source says and decides nothing:
  - Ticket 21 quotes open question 20 as "an earlier declaration", where it had "an earlier one".
  - Ticket 21 says "how five comparables treat an identical redeclaration", where it had "four ways"; research 15 lists five.
  - Ticket 21 says the case of a table declared during a run "is researched separately in ticket 23", where it had "is put to the maintainer separately in ticket 20".
  - Ticket 24 quotes open question 18 whole, where it had stopped after two of its four sentences.

#### The form of a ticket

- **Tickets 20 to 24**: `**Status:**`, `**Blocked by:**` and, in tickets 21 to 24, `**External precondition:**` moved from above the checklist to directly under the title, before "What to build". No field's text changed.
- **`CONTEXT.md`**: "How to work a ticket" gains a last bullet stating that order for a new ticket, as previewed (question 38). Tickets 01 to 19 keep their order.

### Adversarial review

One key moment, before hand-back, as the ticket says. Two rounds.

- **Reviewers.** Codex (codex-cli 0.172.0) with `gpt-6-astra`, the model `REVIEW.md` prefers, at its default reasoning effort, `medium`, in a read-only sandbox, one per lens; each session header names the model. The author ran on Claude Opus 5.5. Each was given `AGENTS.md`, `CONTEXT.md`, `REVIEW.md`, the handbook page, this ticket without its hand-back, the answers section of this hand-back alone, `git diff main -- docs/ .scratch/client-spec/CONTEXT.md`, the status-line diff, tickets 21 to 24, the specification on this branch and on `main`, and the research files and tickets 11 to 19 as evidence, with the ticket's four questions. They were not given "What changed" or the previews.
- **Triage.** One fresh Claude Code subagent on Claude Opus 5.5 (`claude-opus-5-5`), neither author nor reviewer, judged every finding.
- **Files.** Prompts, findings and triage are under `ai_tmp/client-spec-review/20/`, which is not committed.

| Lens | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| Conformance | 1 | `CONTEXT.md:76` replaced its text where answer 24's option said each line is kept | Invalid as framed: the line is the text of the preview the maintainer approved. Valid, low, against this hand-back, which said `:76` kept its text | "What changed" for `CONTEXT.md` now says `:76` was reworded as previewed, and how |
| Conformance | 2 | Ticket 24 gave open question 18's old gist, though establish is settled final | Valid, low | "18: what core is renamed to, and whether there is a better name than confluence." |
| Breakage | 1 | `ConfirmPosition`'s comment says one collector confirms, but the rule accepts any collector and no caveat says so | Valid, low (suggested medium) | The comment adds "The rules do not model which collector that is: they accept a confirmation from any collector." No rule changed |
| Triage | – | `CONTEXT.md:5` says nothing there is a decision, above five dated decision notes | Raised in triage; a question for the maintainer | Put as question 27; a dated note added |

The first round's fixes were small, so no second round was needed for them.
**Second round**, after the author's advisor noted that the first round checked the specification against the answers but no one had checked the questions against the research. One Codex reviewer (`gpt-6-astra`, read-only) was given the answers section and the research files, and asked whether each question and chosen option stated the research accurately and completely, and whether any gap was material to the choice. A fresh Claude Code subagent on Claude Opus 5.5 triaged its nine findings. Before the round, the author read research 16's Fit S and Fit G, which the ticket points at open question 14 and question 3 had not cited.

| # | Question | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1 | 3 (open question 14) | Left out research 16's evidence on a child's failure, and research 13's costs of a dead worker | Valid in part; not material | Research 16's evidence there bears on how a dead data writer is reported, the register's entry on reporting the client's own failures (research 16 `:7524`), not on staying stopped. Research 13's costs of a dead worker (`:1904`) do not arise under this specification's rules, which mark the data writer stopped, count the batch in hand and end the run without it; its costs of restarting (`:1905`), also left out, favour stopping |
| 2 | 3 | "Erlang/OTP and Akka restart with a limit" repeats research 13's summary (`:1900`); its section on Akka (`:1619`) says typed actors stop by default and limits are opt-in, and its fit holds Akka's reason for stopping by default (`:1810`), "strictly less complex to implement and uses less resources" (`:1642`) | Valid; not material | Recorded here. The omitted reason supports the option chosen. Research 13 contradicts itself at `:1852`, which says no comparable's stated why supports either way |
| 3 | 8 | "none states why size" is the author's, not the research's | Valid in part; not material | Fluent Bit #2408 and PostgreSQL c655077 state disk-space reasons for the size bounds they introduced (research 12 `:1051` to `:1061`, `:2082` to `:2088`; fit `:2492`). No source compares size with age. The correction strengthens the answer |
| 4 | 21 (a strict fake) | Left out the stated reasons for strictness and the cost of the option chosen | Valid; material | Put again as question 29, with the evidence. The answer stands |
| 5 | 2 (open question 12) | Left out SQLite's retryable `COMMIT` and the unknown frequency of transient local failures | Valid in part; not material | Research 13 calls SQLite "Nearest to a local store, and not a retry of a batch" (`:1890` to `:1891`), and no source shows such a conflict under one data writer |
| 6 | 10 (open question 7) | Left out readers that share the work (NATS `AckAll`, Kafka share groups) | Valid; material | Put again as question 30, with the evidence. The answer stands |
| 7 | 11 (open question 25) | "PostgreSQL's stream carries the current end of WAL" is what its protocol documentation says; in a logical stream the walsender fills that field otherwise (research 12 `:2572`) | Valid; not material | Recorded here; the question was left open |
| 8 | 14 (column ids) | Left out that matching by name means a rename needs an alias, and a dissent (research 15 `:3202`) | Valid; not material | Recorded here; the question had named rename as what Delta's ids buy |
| 9 | 6 (ticket 13's wording) | The summary said no library read restarts a dead worker, dropping sentry-python's exception | Valid; not material | Recorded here; question 3 disclosed the exception, and the applied comment keeps it |

No question 3 was put again, so question 4 (open question 30) stands. The round's files are under `ai_tmp/client-spec-review/20/km1-round-2/`.
 The triage verdict on conformance 1 rests on the preview's text, which the triager could not see in the repository: the author supplied it, and it is in the dialog recorded in this session.

**Third review**, on 2026-12-01, after the pull request was opened, at the maintainer's request: "Request a adversarial review from antigravity (`agy`) from neon." It covered the whole branch at `9e1cf46`, including the first round's fixes and the later changes that no reviewer had seen.

- **Reviewers.** Antigravity CLI (`agy` 1.5.20) with Gemini 4 Neon (High) (`gemini-4-neon-high`), in plan mode and its sandbox, one per lens (conformance and breakage); each output names the model. `REVIEW.md` names Codex and Claude Code only; the maintainer named this tool and model for this round. The CLI's headless mode refuses shell commands, so the reviewers worked from file reads, with `main`'s specification given to them as a file. The author ran on Claude Fable 5.2 (`claude-fable-5-2`) for this round.
- **Inputs.** Rebuilt at `9e1cf46`: this ticket without its hand-back, the answers section (questions 1 to 30), the branch's diff of `docs/`, `CONTEXT.md` and `REVIEW.md`, the status-line diff, tickets 21 to 24, both versions of the specification, and the research files and tickets 03 to 19 as evidence. They were told not to read the earlier rounds' files, and were not given "What changed", the open points or the previews.
- **Triage.** One fresh Claude Code subagent on Claude Fable 5.2, neither author nor reviewer, judged all eighteen findings, nine per lens, and confirmed the pull request numbers in the status lines of tickets 12 to 16 against `git log` and `gh pr list`, which the reviewers could not check.
- **Files.** Under `ai_tmp/client-spec-review/20/km2-round-1/`, which is not committed.

Findings both lenses made are listed once. C is the conformance lens and B the breakage lens.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| C1, B2 | `EveryWriteIsCountedOnce` says open question 24 "leaves" the write "without an outcome", which the question now settles | Valid, low (suggested medium): stale, not contradictory | Put as question 31; the sentence states the settled part |
| B2, second half | The rule-order comment in the writing section does not flag the unmodelled discards of open questions 24 and 30 | Invalid: the comment and the rules are unchanged from `main`, the rules still accept rows until the queues fill, and each unmodelled decision is recorded as "Settled" in its open question, as the ticket says | None |
| C2, B4 | Ticket 21 says the late-declaration case "is put to the maintainer separately in ticket 20"; ticket 23 owns it | Valid, low (suggested medium) | Corrected |
| C3, B6 | Ticket 21 misquotes open question 20: "an earlier one" for "an earlier declaration" | Valid, low | Corrected |
| C4, B6 | Ticket 21 says research 15 records "four ways" comparables treat an identical redeclaration; it lists five comparables | Valid, low | Corrected |
| C5, B5 | `CONTEXT.md`'s dated note on open question 8 names only "the size" as open | Valid in part, low: incomplete, not false | Put as question 37; the note names the configuration |
| B5, first half | Open question 8 drops "unit" from what stays open | Invalid: the question settles no value and no unit, so "What is the size bound" leaves both open; any rewording would change what an open question asks | None |
| C6 | `CONTEXT.md:80` rewrites its line where answer 24's option said each line is kept | Invalid as framed: the first round's conformance 1, already recorded above; the line is the preview's text | None |
| C7, B3 | `CONTEXT.md:44` still lists "a pull" as a leaning to cite | Valid, low (suggested medium) | Put as question 34; a dated note added |
| C8, B7 | "until it is decided" above `DataWriterDiesUnexpectedly` reads as if the settled discard were undecided | Valid, low | Put as question 32; the comment names open question 30 |
| C9, B8 | `REVIEW.md:8` and `:33` do not name ticket 20, though its table now does | Valid, low | Put as question 35; both lines name it |
| B1 | Tickets 03, 06, 07, 08 and 10 cite open questions as they stood before the decisions, and nothing flags it | Valid in part, low (suggested medium): the open point here named 03, 06 and 08 but not 07 and 10, nor every stale citation | Put as question 36; a dated note added to each of the five |
| B9, first half | Ticket 24 quotes open question 18 without its last two sentences, unmarked | Valid, low | Corrected: quoted whole |
| B9, second half | The glossary says both provisional names "may be renamed", though core is settled to be renamed | Valid in part, low: imprecise, not false | Put as question 33; the introduction says which is which |

The fixes are small and each of the seven that needed a decision was the maintainer's choice from a preview, so no further round was run. No reviewer has seen the text those fixes left.

### Open points

- **What stays open in the specification**, each with its "Until decided" behaviour: open question 8 (the size and its configuration), 13 (a version or a hash), 15 (the form of a push), 17 (one process per container), 18 (core's new name; a better name for confluence), 20, 23, 24 (which counter), 25, 27 and 30 (which counter; rows already queued).
- **Settled parts the rules do not model yet**: the size bound and oldest-first removal (8), the discard after the data writer dies (30), the discard of a write naming another confluence's table (24), and that one collector confirms (`ConfirmPosition`'s comment). Each says so where it is stated.
- **Reassess after the MVP**: that a dead data writer stays stopped is the maintainer's choice for the MVP, as `DataWriterDiesUnexpectedly`'s comment says.
- **Research tickets written here**: 21 (open question 20), 22 (open question 27), 23 (a declaration refused during a run, ticket 15's case that ticket 16 never picked up) and 24 (names for core and confluence). Each needs web research authorised before it starts.
- **`REVIEW.md` does not name Antigravity.** It names Codex and Claude Code as reviewers. The third review used the tool and model the maintainer named, and `REVIEW.md` was not edited to add it.
- **The previews are not in the repository.** Each answer here records the option's text; the exact text each preview held is in the session's dialog, and "What changed" names every place the committed text differs from a preview.
- **Not reviewed after the fixes**: the third review read the whole branch at `9e1cf46`, including the first round's fixes and the changes after question 28. The fixes it led to (questions 31 to 37, and the corrections to tickets 21 and 24) were seen by no reviewer.
- **Open question 26 was not put.** Its open parts (the bound, the batch unfinished at it, and the run, data writer and claim afterwards) are unchanged. None of this ticket's answers bears on them; research 16's D1 to D4, G1 to G7 and S1 to S7 do.
- **Tickets that cite what is now decided.** Tickets 03, 06, 07, 08 and 10 each carry a dated note from this ticket saying what changed (question 36); their text below the note is as it was written, so it still cites open questions 7, 12 and 14, now removed, and the old gists of 8, 15 and 17. Ticket 03 (a configurable wait at shutdown) names open question 15 as its precondition, and the maintainer's note there reads "If we go with a push model we can revisit": the push is now decided, so that revisit is due when ticket 03 is picked up. Tickets 04, 05 and 09 cite only open questions this ticket did not change. Tickets 11 to 19 are handed back and were not swept.
- **Akka's stated reason for stopping by default** (research 13 `:1642`, held to fit at `:1810`) could be cited beside the maintainer's reason in `DataWriterDiesUnexpectedly`. It was not put; the comment says the decision does not rest on the seven libraries, which do not include Akka.

### Gates

- **Baseline**, at `2c42ce1`, on the untouched worktree, with its log outside the worktree:

  > All checks passed and the worktree is unchanged.

- **After each set**: `just check-specs` and `just analyse-specs` reported no diagnostics and no findings, and `just check-docs` validated 26 pages and 28 canonical topics.
- **Before the review**, at `0d003d2`:

  > All checks passed and the worktree is unchanged.
- **`/code-review`** (low, on `main...HEAD`) reported nothing. It said the diff holds no code and that it did not read the prose or specification hunks, so it is not evidence about them; the review above is.
- **Final**, at `a2cb010`, with every answer, the review and its fixes. The commit that records this line changes only this section.

  > All checks passed and the worktree is unchanged.
- **After the second round**, at `c3c757a`, with the answers put again and the round recorded. The commit that records this line changes only this section.

  > All checks passed and the worktree is unchanged.
- **After the third review**, at `66531c2`, with questions 31 to 37, the corrections and the round recorded. The commit that records this line changes only this section.

  > All checks passed and the worktree is unchanged.
