# 11: Confirm the Derived statements

**What to build:** Every statement the client specification marks "Derived" has been put to the maintainer and is either confirmed or corrected. Afterwards a reader can trust that an unmarked statement is something the maintainer answered, and nothing is built on a guess.

A "Derived" statement follows from the maintainer's answers during the elicitation but was never put to them directly. Search the specification for "Derived" to find them: there were 29 such lines when this ticket was last revised, and some hold more than one statement. The handbook's page on working with the specifications says to confirm a Derived statement before building on it.

Eight were listed in the plan the maintainer approved before the specification was written, and were not corrected then. They are still marked, because not correcting a list is weaker than confirming each item. Two of them, on the stamp and the position, are now one: open question 11 has since decided where a row's time comes from (pull request 6), which leaves only when it is taken:

- Nesting establish inside an open establish fails loudly. One after another is fine; each is a new run.
- The fake core applies the same declaration, row and tenant rules as the production core and records every write with its outcome. It has no data writer, no local databases and no queue bound.
- A client handle may be used from several threads or tasks at once.
- A row's position and its observed time are both taken when it is accepted, so a row lost afterwards leaves a visible gap.
- A tenant-scoped keyed state table holds the latest value per tenant and key. Unattributed rows form their own group.
- A row exactly at the maximum row size is accepted.
- A declared table lasts as long as its confluence. Nothing removes one.

The rest were added while the specification was written and have never been listed for approval. Among them: the order in which a write is checked; what the stored position is and that a hand-over offers nothing above it; that a confirmation above the stored position is refused; that per-table counters belong to a run; that the location is an argument to establish and not configuration; that a table is known by its namespace and name; what a forked child's copy of a confluence carries; and that a loss at shutdown is logged like any other loss. Read the specification for the full set: this list is a summary and may be stale.

The interim behaviours that open questions carry ("Until decided") are a separate thing. Each belongs to its open question and is not confirmed here.

How to run it: put the statements to the maintainer in plain language, a few related ones at a time, each with the consequence of the opposite answer. For each, the maintainer confirms it, corrects it, or says it is undecided.

**Ticket 16's findings:** `.scratch/client-spec/research/16-client-shape-and-failure-posture.md` bears on this ticket. It bears on four Derived statements: an establish nested inside an open one and a handle shared between threads ("What the findings bear on"), the fake core's rules (stated behaviour 5), and what a forked child's copy carries (stated behaviour 3). It confirms none of them. Review the report and its findings with the maintainer: the verdicts on its five stated behaviours, the rule they rest on (a stated why must fit the whole behaviour), and the question for the maintainer in behaviour 3 are open, not decided. Behaviour 4's verdict rests on `writer_has_stopped`, which is marked Derived and is also open question 26's "Until decided" rule, so it belongs to that open question. Read it before starting. Its fits and verdicts are findings, not decisions: the maintainer has said they are not guaranteed to be applied, and they stay open for the tickets they bear on.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at two key moments: after the maintainer's answers are recorded verbatim in this ticket's hand-back and before the specification changes; and before hand-back. Questions to put to the reviewers:

1. Was every statement marked "Derived" put to the maintainer? Compare the statements asked against a fresh search of the specification, not against this ticket's summary.
2. Is each recorded answer the maintainer's own words, and was a marker removed only where they confirmed that statement: not on silence, and not on one "yes" given to several statements with different consequences?
3. For each corrected statement, is every rule, invariant and guarantee that depended on it brought into line, with no contradiction left?
4. Was an "Until decided" behaviour confirmed along the way, or an open question resolved?

**External precondition:** The maintainer's time. Nothing else gates it.

**Blocked by:** None (can start immediately).

**Status:** handed back on 2026-11-26: every answer recorded, the specification changed, nothing pushed

- [x] Every statement marked "Derived" in the specification has been put to the maintainer, in plain language, with what the opposite answer would mean
- [x] A confirmed statement loses its "Derived" marker and is otherwise unchanged
- [x] A corrected statement is rewritten as the maintainer answered, with every rule, invariant and guarantee that depended on it brought into line
- [x] A statement the maintainer calls undecided becomes an `open question`, with the interim behaviour stated if one holds
- [x] No statement is confirmed by the agent, and no existing open question is resolved
- [x] Handbook text that restates the specification (the glossary, the count of open questions, and the meaning of the "Derived" marker) is updated in the same change
- [x] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [x] The maintainer's answers are recorded verbatim in the hand-back before the first review; the adversarial review ran at each key moment as `REVIEW.md` says; and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added

## Hand-back

### The maintainer's answers

Recorded on 2026-11-24, round by round, each round appended before the next was put. Every statement was put through the question dialog as a question of its own, in the words quoted below. The answer is the label the maintainer chose. Anything they typed is quoted after it and marked as typed.

The specification was at commit `c3a33eb` when the questions were put, and the line numbers are its lines at that commit. A fresh search for "Derived" there gave 30 marked lines and the definition of the marker at line 12. They hold the 41 statements of the approved plan, and eight of those were split where one statement held parts whose opposites differ, so 51 questions were put, not counting follow-ups. A split statement keeps its number with a letter.

Three sets of choices were offered. The dialog adds "Other" to each for free text.

- **Most statements.** "Confirm": "The statement stands as written. Its "Derived" marker is removed and nothing else changes." "Correct": "The statement is wrong. A follow-up question asks for the right wording, or give it now under Other." "Undecided": "It becomes a new open question, and the statement stays as the behaviour that holds until that is decided."
- **A statement that is the interim behaviour of open question N.** "Leave to question N": "Nothing is confirmed. The marker becomes a pointer to open question N, whose text is unchanged." "Correct the interim": "The behaviour that holds until open question N is decided is wrong. A follow-up asks for the right wording, or give it now under Other. The question stays open."
- **A statement that touches an open question without being its interim behaviour.** The first set, with the question saying what is not being decided.

#### Round 1

**1** (line 166). "The specification says: a declared table lasts as long as its confluence, and nothing removes one. The opposite would mean there is a way to remove a declared table, which would need rules for what happens to its queue and its counters. Do you confirm the statement?"

Answer: "Confirm"

**2** (line 201). "The specification says: a row whose size is exactly the maximum row size is accepted; only a larger row is refused as oversize. The opposite would mean the limit is exclusive, and a row exactly at the maximum is refused as oversize. Do you confirm the statement?"

Answer: "Confirm"

**3** (line 416). "The specification says: the location of the local databases is an argument to establish, not a configuration value, so that two establishes can name different locations. The opposite would mean one fixed location per process, taken from configuration, and two establishes could not differ. Do you confirm the statement?"

Answer: "Confirm"

Note added on 2026-11-25, after the second review (a suspicion under the breakage lens, judged valid and low); the question above is as it was put. The opposite given was one fixed location per process, taken from configuration. A location taken from configuration by default, which establish may name differently, is another possibility the question did not offer. The statement confirmed is that the location is an argument to establish and not a configuration value, so that two establishes can name different locations; that is what loses its marker.

**4** (line 89; choices for open question 20). "The specification says, as the behaviour that holds until open question 20 is decided: a keyed table's key is compared as written, order included. So redeclaring a table with the same key columns in a different order is a conflict and fails loudly. The opposite would mean the same key columns in another order is an identical redeclaration. Open question 20 already asks which columns may form a key and whether their order matters. Do you leave this to open question 20, or is the interim behaviour wrong?"

Answer: "Leave to question 20"

#### Round 2

**5** (line 439; choices for open question 10). "The specification says, as the behaviour that holds until open question 10 is decided: within a confluence a table is known by its namespace and name together, so two declarations collide only when both match. The opposite would mean a table is known by its name alone, and one name could not sit in two namespaces. Open question 10 already asks whether every table belongs to exactly one namespace and whether there is a default namespace. Do you leave this to open question 10, or is the interim behaviour wrong?"

Answer: "Leave to question 10"

**6** (line 415; choices for open question 16). "The specification says, as the behaviour that holds until open question 16 is decided: neither the queue capacity nor the maximum row size is taken to be negative, and nothing today refuses or defines a negative value. The opposite would mean something must refuse or define a negative value now. Open question 16 already asks which values are valid and what refuses one that is not. Do you leave this to open question 16, or is the interim behaviour wrong?"

Answer, typed: "Negatives are not allowed."

**6, follow-up.** The typed answer did not say whether it restated the interim or changed it, so this was put: "On the queue capacity and the maximum row size, you typed "Negatives are not allowed." The specification today says only that neither is "taken to be negative": it assumes it, and names nothing that refuses a negative value, because open question 16 asks which values are valid and what refuses one that is not. Which of these did you mean?"

The choices, in the agent's wording:

- "Same as today": "Your words restate the interim. The specification keeps assuming neither is negative, nothing refuses one yet, and open question 16 is unchanged. Nothing is confirmed."
- "Settled: not valid": "You are deciding one part of open question 16: a negative queue capacity or maximum row size is not a valid value. The question records that as settled. What refuses one, and when, stays open in it."
- "Refused now": "You are correcting the interim: the specification should say now what refuses a negative value. A follow-up asks what refuses it and when."

Answer: "Settled: not valid"

**7** (line 479). "The specification says: an establish nested inside an establish that is still open on the same confluence fails loudly. The opposite would mean the nested establish is silently ignored, or that it replaces the open run. Do you confirm the statement?"

Answer: "Confirm"

**8** (line 479). "The specification says: one establish after another on the same confluence is fine, and each is a new run. The opposite would mean a confluence can be established only once in the life of a process. Do you confirm the statement?"

Answer: "Confirm"

#### Round 3

Statements 9 and 10 were each split in two.

**9a** (line 496). "The specification says: a fake core applies the same declaration, row and tenant rules as the production core. The opposite would mean a test under a fake core could accept a declaration or a write that production would refuse, or refuse one production would accept. Do you confirm the statement?"

Answer: "Confirm"

**9b** (line 497). "The specification says: a fake core applies the maximum row size too, so a row larger than it is refused as oversize under a fake core as it is in production. The opposite would mean a fake core accepts a row of any size, and a test would pass a write that production refuses as oversize. Do you confirm the statement?"

Answer: "Confirm"

**10a** (line 498). "The specification says: a fake core has no queue bound, so a write under a fake core is never refused as queue-full. The opposite would mean a fake core can report queue-full, and a test could exercise that outcome. Do you confirm the statement?"

Answer, typed: "I just want to confirm that when we say that with the production core it refuses when the queue is full, is that seen by the user of the client? Does the user of the client see that refusal or not? If they don't see it, then it's not necessary for fakes to replicate this behavior unless a specific fake or mock is being used to test that behavior internally. But definitely no user-facing. Fake would need to replicate that behavior. Let me know. Let's confirm."

**10a, put again.** The typed answer asked a question and confirmed on a condition, so the question was answered from the specification and the statement put again: "You asked whether the user of the client sees a queue-full refusal. In the specification they do not: a write never fails, never blocks and returns nothing to the caller. A refusal shows only to the host, as the rejected.queue_full counter in the diagnostics snapshot and as a WARNING log record. With that answered: the specification says a fake core has no queue bound, so a write under a fake core is never refused as queue-full. The opposite would mean a fake core can report queue-full, and a test could exercise that outcome. Do you confirm the statement?"

Answer: "Confirm"

**10b** (line 498). "The specification says: a fake core has no location, no data writer and no local databases. The opposite would mean a fake core stores rows somewhere, in memory or on disk, and has something that does the storing. Do you confirm the statement?"

Answer: "Confirm"

Note added on 2026-11-25, after the first review (breakage finding 3b); the question above is as it was put. The opposite given for 10b said "in memory", which overlaps the fake core's record of writes (`RecordedWrite`, which keeps each write's values). The statement confirmed names only the location, the data writer and the local databases, and the fake core has none of them. The record itself was put and confirmed in 16a, 16c, 17 and 18a.

**An aside from the maintainer on round 3**, sent as a message while round 4 was being answered: "As an aside for the fakes, for some of those questions, I think it is context dependent. For many fakes, and definitely any fakes that we would provide to the user of the client, these decisions that we have confirmed are probably correct. But for internal testing purposes, maybe more nuanced and situational."

**Round 3, scope put after the aside.** "You said the fake-core answers are "probably correct" for "any fakes that we would provide to the user of the client", and "more nuanced and situational" for internal testing. The specification describes one fake core only: the one establish gives a confluence, which the client's users test against. It says nothing about test doubles inside the client's own tests. Do your four confirmations from the last round (same declaration, row and tenant rules; the maximum row size applies; no queue bound; no location, data writer or local databases) stand for that user-facing fake core?"

The choices, in the agent's wording:

- "Yes, they stand": "The four markers come off. Test doubles internal to the client stay outside the specification, which keeps saying nothing about them."
- "Not all of them": "At least one of the four is not confirmed for the user-facing fake core. A follow-up asks which, and its marker stays until then."
- "Undecided": "None of the four markers comes off. What the user-facing fake core does becomes a new open question, with today's statements as the behaviour that holds until then."

Answer: "Yes, they stand"

#### Round 4

Statement 13 was split in two and statement 14 in three. Statements 13 to 15 were put before 11 and 12, which lean on what a forked child is.

**13a** (line 155). "The specification refuses a production establish in a "forked child", and defines one as: a process made by forking a process in which a confluence existed. So a worker forked from a parent that had only created a confluence, and never established it, is a forked child and cannot establish a production core. The opposite would be another test, such as "forked from a process that had an establish open", under which that worker could establish. Do you confirm the definition?"

Answer, typed: "I'm inclined to confirm, but the "So a worker forked from a parent that had only created a confluence, and never established it" bit has me wondering. For example, what if we were to have a parent process in Python that then used a subprocess module to create child processes that would be worker processes? Ideally, if those worker processes independently established one another, we would want to support that. But I guess we need to defer this support for this for now for the same reasons that we deferred supporting for child processes in the first place is that we still need to decide how to handle collection. And for now, we want to keep things as simple as possible."

**13a, follow-up.** The typed answer leaned towards confirming and raised a case the wording does not settle, so this was put: "On the forked-child definition you were inclined to confirm, and raised workers started with Python's subprocess module. Two facts from the specification. First, its fork rules describe a child that inherits a copy of the parent's memory, confluence included (os.fork, a pre-fork server); it does not say whether a worker started as a new program (subprocess, spawn) is "made by forking". Second, a process that is not a forked child may establish a production core at any location no live process holds, so if such a worker is not a forked child it can establish today at a location of its own; several processes on one location stay refused (open questions 1 and 17). How should the definition stand?"

The choices, in the agent's wording:

- "Confirm as written": "The definition stands word for word and loses its marker. Whether a worker started as a new program counts as a forked child stays unsaid."
- "Inherited memory only": "A correction that narrows it: a forked child is one that inherited the parent's memory. A worker started as a new program is not one, and may establish at a location of its own."
- "Any child process": "A correction that widens it: any process started by a process in which a confluence existed is a forked child, however it was started, and cannot establish a production core for now."
- "Undecided": "It becomes a new open question on what makes a process a forked child, with today's wording as the behaviour that holds until that is decided."

Answer: "Confirm as written"

**13b** (line 156). The sentence sits beside the marker and outside its brackets, and was put so that nothing on the line went unasked. "The specification says: whether a process is a forked child is fixed for the life of the process, and nothing the process does later changes it. The opposite would mean a forked child could stop being one, for example after creating a confluence of its own, and could then establish a production core. Do you confirm the statement?"

Answer: "Confirm"

**14a** (line 531). "There is no fork support yet. The specification says: the copy of a confluence that a forked child inherits is a confluence of its own, separate from the parent's. The opposite would mean the child shares the parent's confluence state, so what the child does would show in the parent's counters. Do you confirm the statement?"

Answer: "Confirm"

**14b** (line 532). "The specification says: a forked child's copy of a confluence carries the table declarations the parent had made at the fork. The opposite would mean the child starts with nothing declared. Do you confirm the statement?"

Answer: "Confirm"

#### Round 5

**14c** (line 533). "The specification says: a forked child's copy of a confluence has no run, even when the parent's confluence had one at the fork. The opposite would mean the child inherits the parent's run, or a share in it. Do you confirm the statement?"

Answer: "Confirm"

**15** (line 532). "The specification says: a forked child's copy of a confluence carries the client handles that were open in the parent at the fork, and they are still open in the child. A write through one is then treated like a write through any open handle. The opposite would mean those handles are closed or absent in the child, and a write through one would be counted differently, as a write through a closed handle. Do you confirm the statement?"

Answer, typed: "Does this contradict our other decisions? Can you provide me more context To ensure understanding and alignment."

**15, put again.** The agent answered in the conversation, from the specification: a fork copies the parent's memory, so a handle whose block was open at the fork exists in the child and its block carries on there; the child's copy has no run and no core can be established on it, so a write through such a handle is discarded and counted on the child's copy as `discarded.not_established`; the opposite would change only the counter, to `discarded.client_closed`; and if open question 23 ever allowed a fake core on an inherited confluence, such a write would be accepted with the tenant the parent bound, which cannot happen today. The statement was then put again: "You asked whether the inherited-handles statement contradicts other decisions. I found no contradiction. A fork copies the parent's memory, so a handle whose block was open at the fork exists in the child and its block keeps running there. Because the child's copy has no run, a write through it is discarded and counted on the child's copy as discarded.not_established; under the opposite it would be counted as discarded.client_closed. That counter is the only difference today. With that context: the specification says a forked child's copy of a confluence carries the client handles that were open in the parent at the fork, still open. Do you confirm the statement?"

Answer: "Confirm"

**11** (line 499; choices for open question 23). "This is about the fake core the client gives its users, not test doubles inside the client's own tests. The specification says, as the behaviour that holds until open question 23 is decided: a fake core is refused, loudly, on a confluence a forked child inherited. The opposite would mean a forked child can establish a fake core on the inherited confluence and test against it. Open question 23 already asks exactly this. Do you leave this to open question 23, or is the interim behaviour wrong?"

Answer: "Leave to question 23"

**12** (line 500). "This is about the fake core the client gives its users. The specification says: a confluence that a forked child creates for itself, after the fork, may be given a fake core. Open question 23 covers only the inherited confluence, so this is not part of it. The opposite would mean no fake core anywhere in a forked child. Do you confirm the statement?"

Answer: "Confirm"

#### Round 6

Statement 16 was split in three.

**16a** (line 700). "This is about the fake core the client gives its users. The specification says: under a fake core, an accepted row is counted in the run's counters as accepted and added to the fake core's record of writes. The opposite would mean a fake run's counters stay at zero and only the record shows the write. Do you confirm the statement?"

Answer: "Confirm"

**16b** (line 701). "This is about the fake core the client gives its users. The specification says: under a fake core, an accepted row is given no position. The opposite would mean rows accepted under a fake core get positions as they do in production, and a test could assert on them. Do you confirm the statement?"

Answer: "Confirm"

**16c** (line 701). "This is about the fake core the client gives its users. The specification says: under a fake core, an accepted row is not queued and not stored. Once it is counted and recorded, nothing more happens to it. The opposite would mean the fake core holds accepted rows in a queue or a store of some kind. Do you confirm the statement?"

Answer: "Confirm"

**17** (line 733). "This is about the fake core the client gives its users. The specification says: the fake core's record of writes includes the writes that were discarded while it was in force, each with that outcome: a write through a handle whose block had ended, and a write made while establish was ending. The opposite would mean a test cannot see those writes in the record. Do you confirm the statement?"

Answer: "Confirm"

#### Round 7

Statement 18 was split in two. Statement 21 was put here, beside the other two on a dropped tenant, and before 19.

**18a** (line 373). "This is about the fake core the client gives its users. The specification says: each write in the fake core's record says whether it dropped a tenant, meaning it was an accepted write that named a tenant for a tenant-free table. A test can then assert that no write dropped a tenant. The opposite would mean the record carries no such flag, and a test could not assert that from the record. Do you confirm the statement?"

Answer: "Confirm"

**18b** (line 375). "This is about the fake core the client gives its users. The specification says: in the fake core's record, the dropped-a-tenant flag is false for every write that was not accepted. So a refused or discarded write that named a tenant for a tenant-free table is not flagged. The opposite would mean such a write is flagged too. Do you confirm the statement?"

Answer, typed: "what do you man by flagged? what is the dropped-a-tenant flag?"

**18b, put again.** The agent answered in the conversation that the flag is the yes/no field `tenant_dropped` each recorded write carries, the field of statement 18a, and that "flagged" meant the field is true. The statement was then put again: "You asked what the dropped-a-tenant flag is. The fake core keeps one entry per write: its table, values, outcome, and a yes/no field, tenant_dropped, which is the field from the previous question. Example: a write names tenant "acme" for a tenant-free table. If the write is accepted, its entry says tenant_dropped: yes. The statement here is about the same write when it is not accepted, say refused as oversize or discarded because its handle's block had ended: the specification says its entry then reads tenant_dropped: no, because nothing was kept and so no tenant was dropped. The opposite would mean the entry reads yes whenever a write named a tenant for a tenant-free table, whatever its outcome. Do you confirm the statement?"

Answer: "Confirm"

**21** (line 335). "The specification says: that a row's write dropped a tenant is not handed over. The collector receives the row with no tenant and is not told the write had named one; the drop shows only in the host's counter and log. The opposite would mean the collector is told which rows dropped a tenant. Do you confirm the statement?"

Answer: "Confirm"

**19** (line 574). "The specification says: a write is checked in a fixed order and counted under the first check it fails. The order is: its handle's block has ended; no run is in force; the run is closing; the row does not fit its table; the row is too large; the queue is full; otherwise it is accepted. The opposite would be another order, so that a write failing two checks is counted under the other one. For example, today a row that both misfits and is too large is counted as invalid, not as oversize. Do you confirm the order?"

Answer: "Confirm"

#### Round 8

Statement 20 was split in two.

**20a** (line 665). "The specification says: a row is given its position when it is accepted, before it is stored. So a row lost after acceptance, in a failed store or at shutdown, leaves a visible gap in the positions. The opposite would mean a position is given when a row is stored: no gaps, and a loss would not show in the positions. Do you confirm the statement?"

Answer: "Confirm"

**20b** (line 665). "The specification says: a row's observed time is read from the client's clock when the row is accepted, not when it is stored. Where the time comes from is already decided (the client's clock); this asks only when it is read. The opposite would mean it is read when the row is stored, so it would show the data writer's timing and not the write's. Do you confirm the statement?"

Answer: "Confirm"

**22** (line 350). "The specification says: a tenant-scoped keyed state table holds the latest value per tenant and key. So two tenants that write the same key each keep a value of their own. The opposite would mean one value per key across all tenants, so one tenant's write replaces another's. Do you confirm the statement?"

Answer: "Confirm"

**23** (line 351). "The specification says: in a tenant-scoped keyed state table, the unattributed rows, those written with no tenant bound, form a group of their own. An unattributed value for a key replaces only an earlier unattributed value for that key, never a tenant's. The opposite would mean unattributed values share a slot with a tenant's value, or replace it. Do you confirm the statement?"

Answer: "Confirm"

#### Round 9

**24** (line 1195). "The specification says: one client handle may be used from several threads or tasks at once. The opposite would mean a handle belongs to one thread or task, and each thread or task needs a handle of its own. Do you confirm the statement?"

Answer, typed: "option 3, undecided. In that open question, be sure to provide a directive to search prior art for inspiration And what is most likely to be expected for users of the rust client versus the Python client."

Option 3 was "Undecided".

Note added on 2026-11-25, after the first review (breakage finding 3c); the question above is as it was put. The opposite given was "a handle belongs to one thread or task". A handle passed between threads or tasks and used by one at a time is a third possibility, which the question did not offer. The answer was "Undecided", so nothing rests on the opposite as it was worded.

**25** (line 747). "The specification says: the data writer holds one batch at a time. It takes the next batch only after the one in hand has been stored or has failed. The opposite would mean it may hold several batches at once. Do you confirm the statement?"

Answer: "Confirm"

**26** (line 748). "The specification says: the data writer takes no new batch once establish has begun to end. The opposite would mean it keeps taking queued rows during shutdown. Do you confirm the statement?"

Answer: "Confirm"

**27** (line 801). "The specification says: in a keyed state table, the latest value for a key is the one with the highest position, whatever order the rows were stored in. A value stored after a newer value for the same key never becomes the key's value. The opposite would mean the last value stored wins, so an older value could overwrite a newer one. Do you confirm the statement?"

Answer: "Confirm"

#### Round 10

Each of these three touches open question 14 without being its interim behaviour, so each had the first set of choices. Statement 29's question also carried "nothing more is stored", which sits under the same marker at line 853.

**28** (line 852). "This is about a data writer that dies: a failure escapes its handling of one batch and stops it. The specification says: the batch it had in hand is lost and counted as a failed store, in the same counter as any other failed store. Whether a dead data writer is restarted is open question 14 and is not being decided here. The opposite would mean that batch is counted under a kind of its own, or not counted at all. Do you confirm the statement?"

Answer: "Confirm"

**29** (line 853). "This is about the time after a data writer has died. That it stays stopped is the interim of open question 14 and is not being decided here. The specification says: while it stays stopped, nothing more is stored, and writes are still accepted into their queues until those fill, after which they are refused as queue-full like any other. The opposite would mean writes are discarded at once after the death, under a counter of their own. Do you confirm the statement?"

Answer, typed: "option 3, undecided. Overall, that sounds fine for now, just as it says this is interim behavior. The thing that I am, even in the interim, undecided about is allowing the queues still to be filled. If we were going to, in short order, restart the writer so that it could drain the queues, that would make sense. But if we're not going to restart the writer and we're just going to hold that data in memory, that's probably unacceptable."

Option 3 was "Undecided".

**30** (line 879). "The specification says: purging is the data writer's work, so nothing is purged once the data writer has stopped, whether it stopped at the end of establish or died. Not being decided here: whether a dead data writer is restarted (open question 14), and what bounds the local databases when nothing is collected (open question 8). The opposite would mean something other than the data writer purges, and can keep purging after the data writer has stopped. Do you confirm the statement?"

Answer: "Confirm"

#### Round 11

Statement 33 touches open question 25 without being its interim behaviour, so it had the first set of choices.

**31** (line 255). "The specification says: the stored position is the highest position at or below which nothing is still waiting to be stored. Every row at or below it is either stored, or lost and counted; none is still queued or in the data writer's hands. The opposite would mean it is something else, such as the position of the highest row stored, which could have rows below it still waiting. Do you confirm the statement?"

Answer: "Confirm"

**32** (line 256). "The specification says: a hand-over offers no row above the stored position, even one that is already stored. That is what keeps a row stored later from having a position lower than one already handed over. The opposite would mean a hand-over offers every stored row, and a later hand-over could then carry a row with a lower position than one already sent. Do you confirm the statement?"

Answer: "Confirm"

**33** (line 866). "The specification says: a confirmation from the collector that names a position above the stored position is refused and changes nothing, because nothing above the stored position was ever offered. Not being decided here: whether a hand-over should also carry the stored position, which is open question 25. The opposite would mean such a confirmation is accepted or clamped, and could confirm rows that were never offered. Do you confirm the statement?"

Answer: "Confirm"

**34** (line 867). "The specification says: a confirmation from the collector that names a position at or below the one already confirmed changes nothing, so the confirmed position never moves back. The opposite would mean the confirmed position can move back. Do you confirm the statement?"

Answer: "Confirm"

#### Round 12

Statements 35 and 37 are one statement that the specification makes in two places. Each place was put.

**35** (line 265; choices for open question 26). "The specification says, as the behaviour that holds until open question 26 is decided: a production run ends only once its data writer has stopped, and a fake run has no data writer to wait for. The opposite would mean a run may end with its data writer still going. Open question 26 already asks whether the end of establish waits for the batch in hand and what bounds that wait. Do you leave this to open question 26, or is the interim behaviour wrong?"

Answer: "Leave to question 26"

**36** (line 916). "The specification says: at the end of establish, the stop is the data writer's own act. Once nothing is queued or in its hands, the data writer stops itself; the end of establish does not stop it from outside. The opposite would mean the end of establish stops the data writer from outside. Do you confirm the statement?"

Answer: "Confirm"

**37** (line 917; choices for open question 26). "This is the statement of the first question in this round, where the specification makes it a second time, beside the rule for the data writer's stop: the run ends after the data writer has stopped. It is the interim behaviour of open question 26 there too. The opposite would mean a run may end with its data writer still going. Do you leave this second place to open question 26 as well, or is the interim behaviour wrong?"

Answer: "Leave to question 26"

**38** (line 1148; choices for open question 26). "The specification says, as the behaviour that holds until open question 26 is decided: the end of establish waits for the batch in the data writer's hands to finish, and nothing bounds how long that wait is. The opposite would mean the end of establish does not wait for that batch, or that the wait is bounded. Open question 26 already asks exactly this. Do you leave this to open question 26, or is the interim behaviour wrong?"

Answer, typed: "It should be bounded."

**38, follow-up.** The typed answer did not say whether it decided part of the question, corrected the interim or stated a leaning, so this was put: "On the wait for the batch in hand at the end of establish, you typed "It should be bounded." Today the specification says nothing bounds that wait, as the interim of open question 26, which asks whether the end of establish waits for the batch in hand and what bounds the wait when a store never returns. Which of these did you mean?"

The choices, in the agent's wording:

- "Settled: bounded": "You are deciding one part of open question 26: the wait is bounded. The question records that as settled. What the bound is, and what becomes of the batch when it is reached, stay open in it, and until then no rule bounds the wait."
- "State a bound now": "You are correcting the interim: the specification should say now what bounds the wait. A follow-up asks what the bound is and what becomes of the batch when it is reached."
- "A leaning only": "Nothing is decided or confirmed. The marker becomes a pointer to open question 26, whose text is unchanged, and your words are kept in this ticket's record."

Answer: "Settled: bounded"

#### Round 13

Statement 41 was split in two.

**39** (line 287). "The specification says: the per-table counters belong to a run, and each establish starts them at zero. The opposite would mean they accumulate across runs for the life of the confluence. Do you confirm the statement?"

Answer: "Undecided"

**40** (line 938). "The specification says: rows discarded at shutdown are logged like any other loss. For a table, the first such row gets one record at once, when establish begins to end, and one more record gives the total when establish has ended. The opposite would mean a shutdown loss gets one record only, or none. Do you confirm the statement?"

Answer: "Confirm"

**41a** (line 1307). "The specification says: the run-wide and per-table parts of the diagnostics snapshot keep describing the most recent run after it has ended, so its counters can still be read. The opposite would mean nothing about a run can be read once its establish ends. Do you confirm the statement?"

Answer: "Confirm"

**41b** (line 1306). "The specification says: the run-wide and per-table parts of the diagnostics snapshot describe the most recent run only. Once a new establish starts, they describe the new run, and the earlier run's numbers can no longer be read through the snapshot. The opposite would mean the snapshot also keeps earlier runs, or sums across runs. Do you confirm the statement?"

Answer: "Undecided"

### After the merges

Recorded on 2026-11-25. Main was merged into this branch twice after round 13, and everything below followed both merges. The first merge (`01226fc`) brought the research of tickets 12 to 16 and the paragraph "Ticket 16's findings" above. The second (`fb4cf58`) brought ticket 17's research, `research/17-platform-facts.md`. Neither merge touched the specification, so the line numbers above still hold.

#### Scope for ticket 17's research

These two questions set how far ticket 17's research is folded into this ticket. They are not statements of the specification, and their answers confirm nothing. They were put through the question dialog, in the agent's wording, before the plan for this step was approved. The "(Recommended)" labels are as they were put.

**Scope.** "I have read ticket 17's research (disk reservation, eviction, DuckDB's one-writer rule and fork, the OTel Arrow posts) against the 51 answers recorded in ticket 11. It contradicts none of them, cites no "Derived" statement, and main added no note about it to ticket 11. It does add evidence to one question already on the agenda: ticket 16's question about a forked child's copy of a confluence. How far should I integrate it into ticket 11?"

The choices:

- "Evidence and hand-back (Recommended)": "The fork evidence is quoted in the forked-child question already on the agenda. The hand-back gains a short section on what research 17 bears on, and the open point on 13a (a worker started as a new program) is reworded to say what the research covers. No statement is put again because of research 17."
- "Add a findings paragraph too": "As the first option, plus a "Ticket 17's findings" paragraph in ticket 11's own text, like the ones tickets 07 and 08 received on main."
- "Put statements again too": "As the first option, plus new questions to you on the statements the research touches. The main one is 13a: a forked child is refused at any location, while DuckDB's rule is per file, so the engine itself would not refuse a child that names a different location."

Answer: "Evidence and hand-back (Recommended)"

**Engine facts.** "DuckDB is a leaning, not a decision, and the specification names no engine. Research 17 records how DuckDB shuts down: a clean close checkpoints the database and deletes its write-ahead log, and after a crash that log is needed to recover data. Research 17 does not connect this to open question 26 (what bounds the wait at the end of establish); that link would be my reading. What should I do with it when I put the open question 26 question to you?"

The choices:

- "Open point only (Recommended)": "The question on open question 26 keeps the evidence it already has, from the libraries surveyed in research 13 and 16. The DuckDB shutdown facts go to the hand-back as an open point for whichever ticket decides open question 26, labelled as resting on a leaning."
- "Quote it in the question": "The question on open question 26 also quotes the two DuckDB sentences, labelled as specific to one engine that is only a leaning, with the link to the question marked as my reading."
- "Leave it out entirely": "The DuckDB shutdown facts appear neither in the question nor in the hand-back. Tickets 07 and 08 already point to research 17."

Answer: "Quote it in the question"

#### The dismissed dialog

On 2026-11-24, after the first review, a dialog of three questions was put and dismissed without an answer. The tool reported: "The user wants to clarify these questions." The three were the guarantee `NothingAcrossRuns` against a changed redeclaration (breakage finding 1), and the two kinds of discarded write in statement 17, each on its own. The first has since been answered in ticket 15's hand-back, question 1 ("Decide with open Q6"), and was not put again. The agent asked twice in prose what the maintainer wanted to clarify. Neither was answered: the merges came first. It was then put through the dialog:

"Yesterday you dismissed a dialog of three questions, and the tool reported that you wanted to clarify them. I have since asked twice in prose what you wanted to clarify, and other work came first both times. The three were: (1) the guarantee NothingAcrossRuns against a changed redeclaration, which you have since answered in ticket 15 ("Decide with open Q6"), so it is not put again; (2) and (3) the two kinds of discarded write in the fake core's record (statement 17), each put on its own, which is optional because you confirmed both in one answer. Is there anything you still want to clarify before the Q&A goes on? Nothing is confirmed or changed by this answer."

The choices, in the agent's wording:

- "Nothing to add": "You have nothing to clarify. Nothing is confirmed, corrected or decided by this choice. The Q&A goes on with ticket 16's findings. Statement 17's two kinds are offered again later, as an optional pair."
- "About the guarantee": "Your clarification was about NothingAcrossRuns. I stop and ask you in prose what you want to say, and record your words before anything else is put. You can also type it now under Other."
- "About statement 17": "Your clarification was about the fake core's record of discarded writes. I stop and ask you in prose what you want to say, and record your words before anything else is put. You can also type it now under Other."
- "About the questions": "Your clarification was about how the questions are put, not about one statement. I stop and ask you in prose, and record your words before anything else is put. You can also type it now under Other."

Answer: "Nothing to add"

#### Round 14: ticket 16's findings on three confirmed statements

Ticket 16's research arrived after rounds 1 to 13, and the paragraph "Ticket 16's findings" above asks that it be reviewed with the maintainer. Each of the three statements it bears on that were already confirmed was put again, with the evidence in the question. The choices for each, in the agent's wording:

- "It stands": "The statement stays confirmed and loses its "Derived" marker, as your first answer said. Ticket 16's finding is recorded in this ticket and changes nothing in the specification."
- "Correct": "The statement is wrong or too strong. A follow-up question asks for the right wording, or give it now under Other."
- "Undecided": "The earlier confirmation is withdrawn. [What the statement covers] becomes a new open question, and the statement stays as the behaviour that holds until that is decided." The bracketed part named the statement in each question: "Whether the fake core applies the same rules", "What a nested establish does", "Whether a confluence may be established more than once".

**9a, again.** "Ticket 16's research arrived after you answered, and this ticket now asks that its findings be reviewed with you. On 2026-11-24 you confirmed: a fake core applies the same declaration, row and tenant rules as the production core. Ticket 16 surveyed ten test fakes in other libraries and found: "None of the ten fakes surveyed promises that it applies the real backend's rules. Three partly deny it". The three: structlog's capture turns the configured processors off; tracing-test ignores the application's RUST_LOG filter; pytest raises on a record that fails to format, where production prints and carries on. Its verdict on the fake core is "Rests on no stated why": it found no other library's stated reason for this rule, and it argues nothing against it. On the other side, the consequence given when the statement was first put still holds: under the opposite, a test under a fake core could accept a declaration or a write that production would refuse, or refuse one production would accept. With that evidence, does your confirmation stand?"

Answer, typed: "Overal I think option 1, So that it provides users a way to experience a production-like experience and the ability to test more easily. Kind of similar to Prometheus client, where you can do assertions against statistics or something that are collected.
That said, I think that there is value in maybe providing two different fakes. One that is more production-like in that it never raises, never causes trouble for the consumer and only collects statistics and other information that we talked about. But then on the other hand, I think that there should also be another fake that is very strict. Provided improperly formatted data or something that's unexpected, it will raise an error in place. It will return an error in place. This might be weirder or more tricky for the Rust client, given the requirements around return types and errors, and given that we don't want to do a panic or anything like that. But for the Python client, it would be easier. Something to consider and investigate further. I would probably investigate this further in a follow-up ticket. That said, it sounds like the more production-like, non-strict fake can go ahead and be confirmed."

Option 1 was "It stands".

**7, again.** "On 2026-11-24 you confirmed: an establish nested inside an establish that is still open on the same confluence fails loudly. Ticket 16's findings, which arrived after. For it: the set-once globals it surveyed (Rust's log, tracing and metrics, and OpenTelemetry Java) refuse a second install; and in tracing and metrics, nested per-thread overrides that are dropped out of order restore the wrong one, a case that refusing a nested establish does not allow (that last step is my reading). Against it: ticket 16's verdict on the failure posture is "Rests on no stated why", and it found no library's stated reason that covers establish failing loudly at all; OpenTelemetry permits failing fast at initialisation and gives no reason. The opposite, as before, would mean the nested establish is silently ignored, or that it replaces the open run. With that evidence, does your confirmation stand?"

Answer: "It stands"

**8, again.** "On 2026-11-24 you confirmed: one establish after another on the same confluence is fine, and each is a new run. Ticket 16's findings, which arrived after. Against it: of the set-once globals it surveyed (Rust's log, tracing and metrics, and OpenTelemetry Java), "None of those allows one after another in production"; OpenTelemetry Java can clear its global for tests only. For it: Python's logging and OpenTelemetry Rust's global can be configured again; and ticket 16 records costs of set-once, such as OpenTelemetry Python warning when Streamlit re-runs a script in one process, and the log crate's designer on tests: "You could make a Once and use that to initialize the logger in every test, but that adds a huge amount of pain to adding new tests." Ticket 16 says none of the facade libraries' reasons covers "a backend with a duration that is given again", and that its verdict is "not about the maintainer's design, which this file does not reopen". The opposite, as before, would mean a confluence can be established only once in the life of a process. With that evidence, does your confirmation stand?"

Answer: "It stands"

#### Round 15: the strict fake, behaviour 3's question, and the other verdicts

**9a, follow-up.** The typed answer to 9a raised a second, strict fake, so this was put: "On the fake core you typed that option 1 stands for "the more production-like, non-strict fake", and that "there should also be another fake that is very strict", one that raises or returns an error in place when given improperly formatted or unexpected data, and that you "would probably investigate this further in a follow-up ticket". I read the first part as: statement 9a stands for the fake core the specification describes today, which never fails a write and records each write with its outcome (if that reading is wrong, say so under Other). The specification has only that one fake core. How should the strict fake be carried from here? Nothing about it is decided by this answer."

The choices, in the agent's wording:

- "Follow-up ticket": "I write a new ticket under .scratch/client-spec/issues/ to investigate a second, strict fake for the Rust and Python clients, quoting your words. The specification does not change because of it."
- "Open question": "The specification gains a new open question: whether there is a second, strict fake core that fails in place. Until it is decided there is one fake core, the one described today. No ticket is written."
- "Both": "A follow-up ticket and a new open question in the specification, as the first two options describe."
- "Open point only": "Your words stay in this ticket's record, and the hand-back lists the strict fake as an open point. No ticket and no open question."

Answer: "Follow-up ticket"

**Behaviour 3, a host that never establishes.** This is ticket 16's question, not a "Derived" statement. "Ticket 16 put a question to you, which you left open there and sent to this ticket. It comes in two cases; this is the first. Today the specification says: with no establish in force, a write is discarded, nothing fails, and the write is counted on the confluence (discarded.not_established). That rule is not marked "Derived" and is not being put again. The case: a host that creates a confluence and writes, but never establishes. Ticket 16 asks: is that a host that has turned the client off, or one whose writes were meant to be recorded? It says the answer decides which other library's reason bears on counting those writes. Its evidence: a library the user has disabled keeps nothing (OpenTelemetry's metrics no-op keeps no state, because users choose it "to disable OpenTelemetry computation overhead and eliminate OpenTelemetry related output"; Sentry with an empty DSN is a no-op), while a running library counts what it drops (Sentry, because "this loss can be invisible to a customer"). Your answer is recorded and changes no rule in this ticket: the write is still discarded and counted. Which is it?"

The choices, in the agent's wording:

- "Turned off": "A host that never establishes has chosen to turn the client off. Recorded as your answer to ticket 16's question for this case. No rule changes here; what follows from it is for a later ticket."
- "Meant to be recorded": "A host that never establishes meant its writes to be recorded, and something went wrong. Recorded as your answer for this case. No rule changes here; what follows from it is for a later ticket."
- "Leave open": "Nothing is decided. The question stays open, as you left it in ticket 16, and this ticket records that it was reviewed with you."

Answer: "Turned off"

**Behaviour 3, a forked child's copy.** "This is the second case of ticket 16's question: a forked child's copy of a confluence. On 2026-11-24 you confirmed that the copy has no run (14c) and carries the parent's open handles (15), so a write through one is discarded and counted on the child's copy. Ticket 16: "No comparable surveyed discards here: sentry-sdk and OpenTelemetry Python start a new worker in the child, so none counts. Whether the visibility reason fits depends on whether the child's writes were meant to be recorded". Ticket 17 adds facts about DuckDB, which is a leaning and not a decision: a child does not inherit its parent's lock on the database file ("Record locks are not inherited by a child created via fork(2)"); it infers that a child writing through what it inherited holds no lock; and "A child that goes on using an instance the parent opened. No DuckDB source covers it." SQLite, given there as a contrast: "Any database connection that is used in a child process must be opened in the child process, not inherited from the parent." Ticket 17 says, of the specification's refusal of establish in a forked child, that these facts "are consistent with it and with other answers, and do not decide between them"; applying that to this question is my reading. Is a forked child's copy one that has turned the client off, or one whose writes were meant to be recorded? Your answer changes no rule here and does not by itself reopen 14c or 15."

The choices, in the agent's wording:

- "Turned off": "A forked child's copy is one where the client is off. Recorded as your answer for this case. 14c and 15 stay confirmed; what follows from it is for the ticket on fork support (ticket 08)."
- "Meant to be recorded": "A forked child's writes were meant to be recorded, and are lost for now because there is no fork support yet. Recorded as your answer for this case. 14c and 15 stay confirmed; what follows is for ticket 08."
- "Leave open": "Nothing is decided. The question stays open, as you left it in ticket 16, and this ticket records that it was reviewed with you."

Answer: "Meant to be recorded"

**Ticket 16's other verdicts and its rule.** "This closes the review of ticket 16's report that this ticket asks for. Ticket 16 gives a verdict on five stated behaviours, by one rule: another library's stated reason must fit the whole behaviour. The verdicts: (1) the shape of a confluence, establish and a client handle: "Rests on a stated why that does not transfer"; (2) the failure posture: "Rests on no stated why"; (3) inert without establish: "Rests on no stated why"; (4) the establish block owns the data writer: "Rests on a stated why that fits this client", to be taken again if open question 26 is decided otherwise; (5) the fake core: "Rests on no stated why". In ticket 16 you kept the rule and wrote: "This isn't a verdict that is guaranteed to be applied. This is still an open question or open questions and should be handled as part of other tickets." Today's questions covered what the verdicts say about statements 7, 8 and 9a and the question in behaviour 3. Is there anything else in the verdicts or the rule that should change something in this ticket?"

The choices, in the agent's wording:

- "Nothing more": "The review is recorded as done. The verdicts and the rule stay as ticket 16 left them: findings, not decisions. Nothing in the specification changes because of them."
- "Something to change": "A verdict or the rule should change something here. I stop and ask you in prose what, or type it now under Other."
- "One by one": "You want each of the five verdicts put as a question of its own, with its evidence, before the Q&A moves on."

Answer: "Nothing more"

#### Round 16: shutdown logging, and the bound in open question 26

**40, again.** The choices were those of round 14, with "How a loss at shutdown is logged" as what "Undecided" would make a new open question, and "Ticket 14's finding" in place of ticket 16's. "On 2026-11-24 you confirmed: rows discarded at shutdown are logged like any other loss. For a table, the first such row gets one record at once, when establish begins to end, and one more record gives the total when establish has ended. Ticket 14's research arrived after. Its verdict on the logging rule: "it rests on no stated why, as the specification applies it. No source read gives a reason for holding the total until the end, and none for applying the rule to every kind of failure." Costs it names for the shutdown case: "A record written at shutdown may meet streams that are already closed" (ddtrace guards its drop records against exactly that), and a process killed before establish has ended never writes the total. For the statement: ticket 14 finds that other libraries' stated reasons do support logging the first occurrence at once; and OpenTelemetry Rust's batch processors write the total of what they dropped as one record at shutdown. The opposite, as before, would mean a shutdown loss gets one record only, or none. With that evidence, does your confirmation stand?"

Answer: "It stands"

**Open question 26, when the bound is reached.** This follows statement 38, where the maintainer settled that the wait is bounded. "On 2026-11-24 you settled one part of open question 26: the wait at the end of establish, for the batch in the data writer's hands, is bounded ("It should be bounded."). Open question 26 also holds two things you did not change: "the batch in hand is finished" (settled earlier), and "the run ends only once the data writer has stopped" (the behaviour until decided). My reading, not the research's: these pull against each other. If the bound is reached while a store has not returned, either the wait goes on past the bound, or the end of establish returns with that batch unfinished and the data writer still going. What other libraries do (tickets 13 and 16): a bounded wait rarely stops the work in flight. tracing-appender waits about 1.1 s and does not join its worker; OpenTelemetry Rust does not join its thread on timeout; in OpenTelemetry Python "a worker that misses the timeout is abandoned, not reported"; Sentry's specification says "Both methods MUST block for at most timeout seconds". From ticket 17, on DuckDB, one engine that is only a leaning: "If DuckDB exits normally, the WAL file is deleted upon exit. If DuckDB crashes, the WAL file is required to recover data." Connecting that to this question is my reading: a store abandoned at the bound may leave work that only a later opening of the database recovers. When the bound is reached, which gives way?"

The choices, in the agent's wording:

- "The bound wins": "You decide one more part of open question 26: when the bound is reached, the end of establish returns, even if the batch in hand is unfinished. "The batch in hand is finished" then holds only within the bound. What the bound is, and how that batch is counted, stay open in question 26."
- "The batch wins": "You decide: the batch in hand is always finished, and the end of establish waits for it. That takes back part of "the wait is bounded" for a store that never returns, so a follow-up asks what the bound then covers."
- "Leave open": "Nothing more is decided. Open question 26 keeps "the wait is bounded" as settled, and what becomes of the batch when the bound is reached stays part of what it asks. A leaning typed under Other is recorded as a leaning only."

Answer: "The bound wins"

Note added on 2026-11-25, after the second review (conformance finding 1 and breakage finding 1); the question above is as it was put. Two things were wrong with it.

- The evidence it gave was on one side. It did not give what research 16 records, read from the source, of Sentry's own Rust client: "the 2 s bound covers only the acknowledgement wait", "the `join` after is unbounded", and "an in-flight HTTP send is waited for" (research 16, line 4480). It did not give the stated reasons behind ticket 16's behaviour 4, the one verdict that "fits this client": a nursery's function "can't return until they've all finished", and eliminating "thread leaks and cancellation delays" (research 16, line 7519). On the other side, it did not give the objection raised on tracing-appender that if a worker fails to stop "the call to join will never complete" (research 16, line 4407).
- Its prose described the end of establish returning at the bound "with that batch unfinished and the data writer still going". Stopping or cancelling the data writer at the bound was not offered. The chosen option's own text settles only that the end of establish returns at the bound, even if the batch in hand is unfinished. What becomes of the run, the data writer and its claim on the location after that return was not put.

The question was put again with both sides, in round 19 below.

#### Round 17: the four statements left undecided

Each of the four statements the maintainer left undecided on 2026-11-24 was put again with the research that has arrived since, to be decided now or kept open.

**24, again.** "On 2026-11-24 you left this undecided, and asked that its open question carry "a directive to search prior art for inspiration And what is most likely to be expected for users of the rust client versus the Python client." The statement: one client handle may be used from several threads or tasks at once. Ticket 16's research has since supplied some prior art, but not all you asked for. For sharing: a handle of Rust's metrics crate is Send + Sync and "keeps recording into the capture from any thread it is moved or cloned to"; "Python's loggers are shared between threads with no work by the caller". A separate matter, about who may end a scope and not about sharing a handle: tracing's guard is "Send but unsafe to send", and metrics' guard is "!Send". What it does not cover: Python asyncio tasks or contextvars. It also does not weigh what Rust users would expect against what Python users would expect. So your directive is not discharged. Do you decide now, or keep it open?"

The choices, in the agent's wording:

- "Keep open": "As you answered before: a new open question, carrying your directive and a pointer to ticket 16's research as what informs it. Until it is decided, a handle may be used from several threads or tasks at once."
- "Confirm now": "The statement stands as written and loses its "Derived" marker. No open question is added. Your directive stays in this ticket's record only."
- "Correct now": "The statement is wrong. A follow-up question asks for the right wording, or give it now under Other."

Answer: "Keep open"

**29, again.** "On 2026-11-24 you left this undecided. The statement: while a data writer that has died stays stopped, nothing more is stored, and writes are still accepted into their queues until those fill, after which they are refused as queue-full. You wrote that it "sounds fine for now", but that you were undecided, "even in the interim", about letting the queues fill: "if we're not going to restart the writer and we're just going to hold that data in memory, that's probably unacceptable." Ticket 13's research has since arrived, and other libraries split. Keep queuing after the worker dies: OpenTelemetry Python ("emit() keeps queuing until the queue is full") and OpenTelemetry Java ("spans queue until the queue is full and are then counted as dropped"). Refuse at once: OpenTelemetry Rust ("Each later span then meets a closed channel") and tracing-appender ("the default lossy mode drops each line and counts it"). sentry-python states the cost you named, as its reason for never letting its worker die: "the buffer would keep filling with nothing draining it, and every later log or metric would be dropped for the rest of the process lifetime." Whether a dead data writer is restarted is open question 14 and is not being decided here. Do you decide now, or keep it open?"

The choices, in the agent's wording:

- "Keep open": "A new open question asks whether writes are still accepted after the data writer dies, or discarded at once. It records your leaning in your words, says the answer may depend on open question 14, and points to ticket 13's research. Until decided, today's behaviour holds: rows are accepted until their queues fill."
- "Discard at once": "A correction, decided now: once the data writer has died, a write is discarded at once and counted, not queued. A follow-up asks which counter counts it. Open question 14 is unchanged."
- "Confirm as written": "The statement stands and loses its marker: rows are accepted until their queues fill. No open question is added, and your concern stays in this ticket's record only."

Answer: "Keep open"

Note added on 2026-11-25, after the second review (conformance finding 2); the question above is as it was put. Research 13 qualifies facts the question gave without their labels. OpenTelemetry Python's behaviour after its worker dies is "Inferred" there. Once its queue is full it evicts the oldest item for each new one, and does not refuse the arriving one. Its `force_flush()` still exports on the caller's thread, so its queue is not left with nothing that can drain it (research 13, line 189). OpenTelemetry Java's and tracing-appender's behaviour after the death are also inferred (lines 302 and 575). sentry-python's quoted reason is the comment on its log and metric batcher's flusher thread (lines 1047 to 1055). Its transport worker is restarted on the next submit (line 962), and that a crashed worker is restarted this way is inferred, as a side effect of a check written for fork (line 1037). The answer was "Keep open", so nothing rests on these omissions.

**39, again.** "On 2026-11-24 you left this undecided. The statement: the per-table counters belong to a run, and each establish starts them at zero. The opposite: they accumulate across runs for the life of the confluence. Ticket 14's research has since arrived. It was written before your answer and took per-run counters as given ("Settled in the proposal"). Its account of what a host can learn from the snapshot rests on that: a host "can see whether a count grew between two reads that show the same run.id". The libraries it read keep counts for the life of an object: OpenTelemetry Rust's batch processor "keeps a counter for its lifetime, which is never reset", and log4j2's counter "belongs to the policy instance and is never reset". Whether such an object is more like a run or more like a confluence here is not something the research says. In the specification today, the three confluence-wide discard counters already run "since the confluence was created"; only the per-table counters are per run. Do you decide now, or keep it open?"

The choices, in the agent's wording:

- "Keep open": "A new open question asks whether the per-table counters belong to a run or accumulate for the life of the confluence, with a pointer to ticket 14's research. Until decided, they belong to a run and start at zero with it."
- "Confirm: per run": "The statement stands as written and loses its "Derived" marker: the per-table counters belong to a run and each establish starts them at zero. No open question is added."
- "Correct: accumulate": "A correction, decided now: the per-table counters accumulate across runs for the life of the confluence. A follow-up goes through what depends on it, such as the snapshot and the totals in the log, before anything is reworded."

Answer: "Keep open"

Note added on 2026-11-25, after the second review (breakage finding 3); the question above is as it was put. Research 14 does not call per-run counters "Settled in the proposal". In its Fit section that phrase covers the two channels, and the six failure kinds under the onset-then-total rule, keyed on one kind for one table within one run. The research does take per-table counters per run as given: its account of comparing two reads that show the same run.id rests on it. It also notes that the snapshot's describing the most recent run is marked "Derived". The answer was "Keep open", so nothing rests on the misattributed quotation, and the statement is not put again.

**41b, again.** "On 2026-11-24 you left this undecided. The statement: the run-wide and per-table parts of the diagnostics snapshot describe the most recent run only. Once a new establish starts they describe the new run, and the earlier run's numbers can no longer be read through the snapshot. (You confirmed the other half: they keep describing the most recent run after it has ended.) The opposite: the snapshot also keeps earlier runs, or sums across runs. Ticket 14's research has since arrived. It describes the snapshot as exposing "the latest run's counters", notes that this is marked "Derived", and rests its comparison of two reads on their showing "the same run.id". It gives no other library's reason for or against keeping earlier runs. My reading: this statement leans on the previous question, because if the per-table counters accumulated across runs there would be no earlier run's numbers to lose. Do you decide now, or keep it open?"

The choices, in the agent's wording:

- "Keep open": "A new open question asks whether the snapshot describes the most recent run only, or also earlier runs, with a pointer to ticket 14's research. Until decided, it describes the most recent run only."
- "Confirm now": "The statement stands as written and loses its "Derived" marker: the snapshot describes the most recent run only. No open question is added."
- "Correct now": "The statement is wrong. A follow-up question asks for the right wording, or give it now under Other."

Answer: "Keep open"

#### Round 18: statement 17's two kinds, and stale text in other tickets

**17, whether to put its two kinds separately.** "On 2026-11-24 you confirmed, in one answer, statement 17: the fake core's record of writes includes the writes that were discarded while it was in force, each with that outcome. The statement names two kinds: a write through a handle whose block had ended, and a write made while establish was ending. The first review asked whether one "Confirm" could cover both. The triage judged that it could, because the opposite is the same for both kinds: a test cannot see that write in the record. This is optional. Do you want the two kinds put to you separately?"

The choices, in the agent's wording:

- "One answer is enough": "Your confirmation of statement 17 covers both kinds, as recorded. Nothing is put again, and the marker comes off as your first answer said."
- "Put them separately": "Two questions follow, one for each kind of discarded write, each with what the opposite would mean. The marker comes off only for a kind you confirm."

Answer: "One answer is enough"

**Stale text in other tickets.** Not a statement of the specification. "Housekeeping, about text outside this ticket. About 40 places in tickets 01, 02 and 12 to 16 and their research files still call statements "Derived" that you have now confirmed or left to an open question. Ticket 14's research also calls per-run counters "Settled in the proposal", which you have just kept open, and research 13 and 16 propose wording that assumes a marker stays. Those files describe the specification as it was when they were written. This ticket may edit only itself. How should they be handled?"

The choices, in the agent's wording:

- "Open point only": "This ticket's hand-back lists the places as an open point. Nothing outside this ticket is edited, and no ticket is written."
- "Follow-up ticket": "I write a new ticket under .scratch/client-spec/issues/ that lists the places and asks for them to be brought into line with the specification after this ticket lands. Nothing else outside this ticket is edited."
- "Leave them as history": "Nothing is done: the other tickets and research files are records of their time. The hand-back says so in one line."

Answer, typed: "Perform the housekeeping "

**Stale text, follow-up.** The typed answer matched none of the choices and widened what this ticket may edit, so this was put: "On the stale "Derived" text in tickets 01, 02 and 12 to 16 and their research files, you typed "Perform the housekeeping". I read that as: bring those places into line on this branch, as part of this ticket, which lets me edit files under .scratch/client-spec/ other than ticket 11. Those research files were each checked by reviewers, and many of the places quote the specification as it was. I would do it after the specification has changed, in a commit of its own. How should the places be brought into line?"

The choices, in the agent's wording:

- "One dated note per file": "Each affected ticket and research file gains one dated note near its head. It says which statements it calls "Derived" have since been confirmed, left to an open question or kept open by ticket 11, and that ticket 14's "Settled" per-run counters are now an open question. The original text is not changed."
- "Edit each place": "Each of the roughly 40 places is reworded so it no longer says "Derived" where that is no longer true, including the proposed wording in research 13 and 16 and ticket 14's "Settled". Quotations of the specification as it was are reworded too, or marked as of their date."
- "Follow-up ticket instead": "I misread you: nothing outside ticket 11 is edited here. I write a follow-up ticket that lists the places, and the work is done there."

Answer: "One dated note per file"

Note added on 2026-11-25, after the second review (breakage finding 3); the questions above are as they were put. Both, and the chosen option's description, say that ticket 14's research calls per-run counters "Settled". It does not (see the note beside 39 in round 17). The dated notes in the other files say what research 14 does say, and do not repeat that sentence.

#### Round 19: after the second review

The second review of key moment 1 found the round 16 question on open question 26 one-sided, so it was put again with both sides. It also found a guarantee whose wording no longer matched statements 22 and 23, which was put as a question of its own.

**Open question 26, when the bound is reached, put again.** "Put again, because a reviewer found my earlier question one-sided. Earlier today you chose "The bound wins": when the bound on the wait for the batch in hand is reached, the end of establish returns, even if that batch is unfinished. Evidence for returning at the bound (research 16): Sentry's specification, "Both methods MUST block for at most timeout seconds"; OpenTelemetry Rust, "On timeout the thread is not joined"; OpenTelemetry Python, "a worker that misses the timeout is abandoned, not reported"; and an objection raised on tracing-appender, that if a worker fails to stop "the call to join will never complete". Evidence for finishing the batch, which I left out: Sentry's own Rust client, read from its source, "the 2 s bound covers only the acknowledgement wait", "the join after is unbounded", and "an in-flight HTTP send is waited for"; and the reasons behind the one verdict of ticket 16 that fits this client (establish owns the data writer): a scope's function "can't return until they've all finished", and eliminating "thread leaks and cancellation delays". That verdict "is to be taken again if open question 26 is decided otherwise". From ticket 17, on DuckDB, a leaning only: "If DuckDB crashes, the WAL file is required to recover data" (the link to this question is my reading). Not being decided here, whatever you choose: what becomes of the data writer, the run and its claim on the location after such a return. With both sides, which gives way when the bound is reached?"

The choices, in the agent's wording:

- "The bound wins": "Your answer stands. Open question 26 records as settled that the end of establish returns at the bound, even if the batch in hand is unfinished. What the bound is, what becomes of that batch, and what becomes of the data writer, the run and its claim on the location after the return stay open in it."
- "The batch wins": "You take the earlier answer back: the batch in hand is always finished, and the end of establish waits for it. That also takes back part of "the wait is bounded" for a store that never returns, so a follow-up asks what the bound then covers."
- "Leave open": "You take the earlier answer back and decide nothing in its place. Open question 26 keeps "the wait is bounded" as settled, and what gives way when the bound is reached stays part of what it asks."

Answer, typed: "We do still want to follow, in the general case, the ideals of structured concurrency. But I suppose that with the production case, the end production case, it probably makes sense that once the bound is reached, the writer is not joined. Is that what option 1 is saying? if so then option 1. Overall, we're probably better off doing what the other clients do."

Option 1 was "The bound wins".

**The guarantee `LatestValuePerKey`, key or slot** (line 1279, and the comment at line 878). Neither sentence was marked "Derived". "A reviewer found one sentence in the specification that no longer matches two statements you confirmed. You confirmed that in a tenant-scoped keyed state table each tenant keeps its own latest value for a key (22), and that unattributed rows form a group of their own (23). The specification calls that unit a "slot": one key, within one tenant marking. But the guarantee on the hand-over, which was never marked "Derived" and so was not put to you, says a keyed state table is handed over as "one row per key, its latest value that is not yet confirmed". Read literally that is wrong for a tenant-scoped table: two tenants that write key 7 are handed over as two rows. A second comment has the same wording: a keyed value is purged only while no newer value "for its key" exists. The rules themselves already work by slot. Should the two sentences say "slot" in place of "key"?"

The choices, in the agent's wording:

- "Say slot": "Both sentences change one word: "one row per slot" and "no newer value for its slot". No rule changes. The description of a keyed state table in general ("holds the latest value per key") stays as it is."
- "Leave as written": "Neither sentence changes in this ticket. The hand-back lists the mismatch as an open point for a later ticket."
- "Something else": "The sentences should say something different. A follow-up asks for the wording, or give it now under Other."

Answer: "Say slot"

**Open question 26, put again after the typed answer.** The agent answered in the conversation that option 1 does say the writer is not joined: the end of establish stops waiting for the data writer once the bound is reached, and returns; and that it says nothing about whether the data writer then carries on or is stopped, or whether the run counts as ended and its location is released. Because the typed answer was conditional on that reading, this was put: "You asked whether option 1 ("The bound wins") says that the writer is not joined once the bound is reached, and wrote "if so then option 1". Yes, it says that: "not joined" means the end of establish stops waiting for the data writer when the bound is reached, and returns, even if the batch in hand is unfinished. It says nothing more. It does not say whether the data writer then carries on or is stopped, or whether the run counts as ended and its location is free for another establish; those stay open in question 26. You also wrote that you "still want to follow, in the general case, the ideals of structured concurrency"; I will record that in your words, as the general aim to which this is the exception. With that answered, do you choose option 1?"

The choices, in the agent's wording:

- "Yes, option 1": "Open question 26 records as settled: the wait for the batch in hand is bounded, and when the bound is reached the end of establish returns without waiting further for the data writer, even if that batch is unfinished. What the bound is, what becomes of that batch, and what becomes of the data writer, the run and its claim on the location stay open in it."
- "No, not that": "That is not what you meant. A follow-up asks, in prose, what you want the end of establish to do when the bound is reached, or type it now under Other."
- "Leave open": "You decide nothing here. Open question 26 keeps "the wait is bounded" as settled, and what gives way when the bound is reached stays part of what it asks."

Answer: "Yes, option 1"

### The hand-back

Written on 2026-11-26. The sections above hold the record of the answers. This one says what was done with them.

#### What changed

- **The specification** (`docs/specs/transect-client.allium`, commit `b42076f`, with the code review's fixes in the commit that follows this hand-back's first). No statement is marked "Derived" any more: a search for the word finds only the header's definition of the marker. No rule, invariant or surface changed, and no guarantee was added, removed or renamed.
  - **Confirmed, marker removed, otherwise unchanged:** 1, 2, 3, 7, 8, 9a, 9b, 10a, 10b, 12, 13a, 13b, 14a, 14b, 14c, 15, 16a, 16b, 16c, 17, 18a, 18b, 19, 20a, 20b, 21, 22, 23, 25, 26, 27, 28, 30, 31, 32, 33, 34, 36, 40 and 41a. Statements 7, 8, 9a and 40 were confirmed a second time, after the research that bears on them was put (rounds 14 and 16).
  - **Left to an existing open question, marker replaced by a pointer:** 4 (open question 20), 5 (10), 11 (23, whose sentence already pointed there), 35 and 37 (26).
  - **One part of an existing open question settled by the maintainer:** 6 (open question 16: a negative queue capacity or maximum row size is not a valid value) and 38 (open question 26: the wait for the batch in hand is bounded; and, in rounds 16 and 19, when the bound is reached the end of establish returns without waiting further for the data writer, even if that batch is unfinished). The rules still model no bound. The guarantee `NothingWaitsAtTheEnd` and the comments beside `writer_has_stopped`, `BeginClosing` and `DataWriterStopsAtTheEnd` separate what is settled, what the rules do until the question is decided, and what stays open.
  - **Kept open, as four new open questions with the behaviour that holds until each is decided:** 24 (open question 27, a handle shared between threads or tasks), 39 (28, per-run or accumulating counters), 41b (29, the snapshot and earlier runs) and 29 (30, writes after the data writer has died). Open question 14 is unchanged.
  - **Two rewordings the maintainer chose in round 19:** the guarantee `LatestValuePerKey` says "one row per slot", and the comment above `PurgeRow` says "no newer value for its slot". They follow statements 22 and 23 and the invariant `OneStoredValuePerSlot`. The general description of a keyed state table, "holds the latest value per key" in the specification and the glossary, is unchanged: the comment on `shares_slot_with` refines it for a tenant-scoped table.
  - **The header** says that every statement marked before 2026-11-26 was put to the maintainer and lost its marker, so that a marker found later is a later one, and describes an open question as the handbook now does.
- **The handbook** (`docs/how-to/work-with-the-specs.md`, same commit): the count of open questions goes from 24 to 28; the row on a "Derived" comment says the same as the header; the row on an `open question` says a "Settled" part is decided, that an interim behaviour is not confirmed merely by being stated, and that a settled part can be ahead of the rules. The glossary needed no change.
- **Ticket 19** (`issues/19-investigate-a-second-strict-fake-core.md`, commit `34d762b`), which the maintainer asked for in round 15. It quotes their words and decides nothing.
- **One dated note near the head of thirteen other files** (commit `3be791c`), which the maintainer asked for in round 18: tickets 01 and 12 to 16, and the research files of tickets 01, 02 and 12 to 16. Each says what became of the statements that file calls "Derived". No other text in them changed. The notes do not say that ticket 14's research calls per-run counters "Settled", as the round 18 option described, because it does not (see the notes beside rounds 17 and 18).

#### What the answers of 2026-11-25 changed outside the specification

- **Ticket 16's question in behaviour 3** is answered: a host that never establishes has "Turned off" the client; a forked child's writes were "Meant to be recorded". Both are recorded only. No rule changed, statements 14c and 15 stay confirmed, and what follows from either answer is for a later ticket (ticket 08 for forks).
- **Ticket 16's five verdicts and their rule** were reviewed with the maintainer, who chose "Nothing more". Its behaviour 4 verdict says it is "to be taken again if open question 26 is decided otherwise". Two parts of that question are now settled and the verdict has not been taken again.
- **The maintainer's aim on the data writer**, in their words from round 19: "We do still want to follow, in the general case, the ideals of structured concurrency." Open question 26 carries it, in the agent's paraphrase. On 2026-11-26 the maintainer saw the paraphrase beside their own words and chose to keep it (round 20).

#### Ticket 17's research

`research/17-platform-facts.md` arrived with the second merge. It contradicts no answer and cites no "Derived" statement: it says itself that "The specification states none of these platform facts." Its fork evidence was quoted in the forked-child question of round 15, and its two sentences on DuckDB's write-ahead log in the questions on open question 26, each labelled as a leaning and with the agent's own reading marked. No statement was put again because of it. What it bears on is listed under "Open points" below.

#### The adversarial reviews

Each review was run by Codex on `gpt-6-astra` (read-only, reasoning effort high), one session per lens, and triaged by separate Claude Code subagents on `claude-opus-5-5`. The author ran on Claude Code. The files are under `ai_tmp/client-spec-review/11/`, which is not committed.

**Key moment 1, round 1** (2026-11-24, after rounds 1 to 13, before the merges).

| Lens, finding | Claim | Verdict | Resolution |
| --- | --- | --- | --- |
| Conformance 1 | One "Confirm" covered several statements in 10b, 16c and 17 | Invalid, each part judged | None needed. For 17 the maintainer was later asked whether to put its two kinds separately and chose "One answer is enough" (round 18) |
| Conformance 2 | The sentence on episode accounting beside the shutdown-logging statement was put to nobody | Invalid | It restates unmarked rules (`OpenFailureEpisode`, `CountIntoEpisode`) and promotes nothing. It was not put on its own |
| Conformance 3 | The intended handbook row said an interim behaviour is never confirmed | Valid | The row now says that being stated does not make it confirmed, and that the question says so where the maintainer has confirmed one |
| Conformance, suspicion on 29 | The reviewer suspected that statement 29's interim had been confirmed along the way. It had not. The triage found a different fault on the same statement, which the reviewer did not raise: folding it into open question 14 would reword a question the maintainer did not change, when "Undecided" promises a new one | Valid, on the triage's point | Open question 14 is unchanged. Statement 29 became open question 30 |
| Breakage 1 | `NothingAcrossRuns` against a changed redeclaration on one confluence | Valid, out of scope | Owned by ticket 15's question 1 ("Decide with open Q6") and open question 6. The guarantee keeps its wording. Open point below |
| Breakage 2 | The intended `NothingWaitsAtTheEnd`, and the reworded open question 26, promised a bound no rule delivers | Valid for the guarantee's wording; invalid for open question 26, which only records the part as settled | The guarantee was reworded then, and again after round 2 (below) |
| Breakage 3a | The opposite given for statement 3 | Invalid in round 1 | Round 2's triage judged the same point valid and low; a dated note sits beside statement 3 |
| Breakage 3b | The opposite given for 10b said "in memory" | Valid, low | Dated note beside 10b |
| Breakage 3c | The opposite given for 24 left out a third possibility | Valid | Dated note beside 24. The answer was "Undecided" |

**Key moment 1, round 2** (2026-11-25, after rounds 14 to 18, before the specification changed). The last round allowed for this key moment.

| Lens, finding | Claim | Verdict | Resolution |
| --- | --- | --- | --- |
| Conformance 1 | Round 16's question on open question 26 gave evidence on one side only | Valid, medium | Dated note beside round 16. The question was put again with both sides (round 19); the maintainer chose option 1 again |
| Conformance 2 | Round 17's question on statement 29 dropped the research's qualifications | Valid, low | Dated note beside it. The answer was "Keep open", so it was not put again |
| Conformance 3 | Ticket 19 said research 16 did not look at how fakes report mistakes | Valid, low | Ticket 19 reworded |
| Conformance 4 | The specification's header defined an open question as what nobody has decided, against the new handbook row | Valid, low | Header reworded to match |
| Breakage 1 | The bounded wait read as a present promise beside rules with no bound, and left out what becomes of the data writer and its claim | Valid, medium | The guarantee, open question 26 and three comments reworded to separate settled, modelled and open. Open question 26 now also asks what becomes of the run, its data writer and its claim on the location |
| Breakage 2 | `LatestValuePerKey` says "one row per key", against statements 22 and 23 | Valid, medium | Put to the maintainer in round 19, who chose "Say slot". Two sentences reworded |
| Breakage 3 | The plan for the dated notes took research 14's "Settled in the proposal" to cover per-run counters | Valid, medium | Dated notes beside round 17's 39 and round 18. The notes in ticket 14 and its research file say what the research does say |
| Breakage, suspicion on statement 3 | The opposite was put as one fixed location per process | Valid, low | Dated note beside statement 3. The confirmation stands on the statement's own words |

**Key moment 2, round 1** (2026-11-25, before hand-back, over `git diff 6cfc0fd..HEAD` at `3be791c`).

| Lens | Findings | Verdict | Resolution |
| --- | --- | --- | --- |
| Conformance | None. The reviewer accounted for every hunk of the specification's diff against a recorded answer, and checked the thirteen dated notes and ticket 19 | Nothing to triage | None needed |
| Breakage | None. The reviewer read the changed specification for contradictions, with the end of establish, the negative values, open questions 27 to 30, "slot" and the counts in particular | Nothing to triage | None needed |

With no finding, no triage subagent ran for this round.

**The code review** (2026-11-26, Claude Code's `code-review` skill at medium effort, over `origin/main...HEAD` at `2d2840a`). It reported nine points. The author judged each; no triage subagent ran, because this is not one of the ticket's two key moments. The fixes were then given to the reviewers of key moment 2 as a second round (the next table).

| Point | Claim | Verdict | Resolution |
| --- | --- | --- | --- |
| 1 | `NothingWaitsAtTheEnd` and open question 26 state a settled return at the bound beside an interim with no bound, and the handbook gives neither precedence | Valid in part | The guarantee and the question already say that the rules model no bound. The handbook row now says that a settled part can be ahead of the rules, and that what the rules do holds in the module until they change |
| 2 | "The stop is the data writer's own act" (statement 36) reads as unqualified now that the bound is settled | Valid as a risk, no edit | The comment's first clause scopes it to the case where nothing is queued or in hand. Statement 36 was confirmed before the bound was settled, and a confirmed statement is not reworded here. What becomes of the data writer at the bound is open in question 26; listed under "Open points" |
| 3 | The key-order interim lost its marker but is not in open question 20's own text | Invalid | The maintainer chose "Leave to question 20", whose option said the question's text is unchanged. The comment says the behaviour holds until that question is decided, which the handbook row covers |
| 4 | Open question 30 paraphrases the maintainer's leaning, where the round 17 option promised their words; and "nothing more is stored" belongs with open question 14 | First part valid; second not adopted | Open question 30 now quotes the leaning. The second part is the wording of round 1's triage, and statement 29 was put with both halves |
| 5 | The confirmed sentence of 41a was reworded to "a run" | Valid | Restored to "the most recent run" |
| 6 | "None is marked today" is a dated claim no gate checks, and other tickets will add markers | Valid | The header and the handbook row now give the date before which every marked statement was put |
| 7 | Open questions 27 to 30 cite research by a bare ticket number, and the repository has two sets of tickets | Valid | Each now gives the research file's path |
| 8 | Ticket 03 has no dated note, and its premise on the batch in hand is now out of date | Valid, outside this ticket's authority | The maintainer's instruction covered the "Derived" notes only. Listed under "Open points" |
| 9 | The guarantee is still named `LatestValuePerKey`, and the glossary has no entry for "slot" | Out of scope | The maintainer chose in round 19 to change the two sentences and leave the general description as it is. No term was added or renamed by this ticket. Listed under "Open points" |

**Key moment 2, round 2** (2026-11-26, over `git diff 3be791c..ac6263e`: the code review's fixes and this hand-back). The last round allowed for this key moment.

| Lens, finding | Claim | Verdict | Resolution |
| --- | --- | --- | --- |
| Conformance 1 | The hand-back said that ticket 18 "also numbers from 27", as if established. Ticket 18 asks for three open questions and gives them no numbers | Valid, low | The open point on numbers now says what ticket 18 does say, and that the collision is likely, not certain |
| Breakage | None. One suspicion: the header's sentence that a marker found in the module "is a later one" could become false if an older branch brings back a marker that was put before 2026-11-26 | Nothing to triage | None needed. No such branch is known; whoever merges one checks |

**What no review could check.** Every reviewer said the same two things. The record in this ticket is the only record of the dialog, so no reviewer could check an answer against what the maintainer was shown or typed. And the research quotations were checked against the research files, not against their sources on the web, because no review of this ticket had web access. Each reviewer's own `just check` failed for want of a writable temporary directory in its read-only sandbox; the gate lines below are the author's.

#### Gates

Each line is the last line of `just check`, headed by the commit it ran on.

- `c3a33eb`, the baseline, on the untouched worktree before the first question: `All checks passed and the worktree is unchanged.`
- `01226fc`, after the first merge of main: `All checks passed and the worktree is unchanged.`
- `fb4cf58`, after the second merge of main: `All checks passed and the worktree is unchanged.`
- `b42076f`, the specification and handbook change: `All checks passed and the worktree is unchanged.`
- `3be791c`, the dated notes in other files: `All checks passed and the worktree is unchanged.`
- `ac6263e`, the code review's fixes: `All checks passed and the worktree is unchanged.`

At `b42076f`, `just check-specs` ended `allium check: 1 specifications, no diagnostics and no findings.` and `just analyse-specs` ended `allium analyse: 1 specifications, no diagnostics and no findings.` `just check-specs` ran after each of the 35 edits to the specification and reported the same each time. `just check-docs` validated 26 pages and 28 canonical topics. All three recipes ended the same way after the edits in `ac6263e`.

The last commit changes only this ticket's hand-back. The gate on it is reported in the session that hands the work back, since a commit cannot quote its own gate. `2d2840a`, which first added the hand-back, had no gate run of its own: `ac6263e` contains it.

#### Open points

Reported, not fixed here.

From the reviews and the record:

- **`NothingAcrossRuns`.** The guarantee says the client enforces nothing about a definition that changed between runs, while a changed redeclaration on one confluence fails loudly. Ticket 15's question 1 left it to be settled with open question 6. One caveat, which is the agent's reading: open question 6 is about the same location, and two runs of one confluence may name different locations.
- **Ticket 16's behaviour 4 verdict** is "to be taken again if open question 26 is decided otherwise". Two parts of that question are now settled, and nobody has taken the verdict again.
- **Open question 26 now asks more.** What becomes of the run, the data writer and its claim on the location once the end of establish has returned at the bound was never put to the maintainer. It is in the question as open. The guarantees `OneDataWriter` and `OneWriterProcessPerInstance` depend on the answer.
- **Open-question numbers.** This ticket adds open questions 27 to 30. Ticket 18 will add three more and gives them no numbers; if it starts from `main`, where the last is 26, it will likely use 27 too. Whichever lands second checks the numbers in use and renumbers if they collide. The dated notes in other files name each question by its gist as well as its number for that reason.
- **Ticket 19's number** was the next free one on this branch. Another branch may have taken it.
- **`CONTEXT.md` and `REVIEW.md` do not know ticket 19.** `CONTEXT.md`'s table of research files does not list `research/19-a-second-strict-fake-core.md`, and `REVIEW.md`'s table of lenses does not name the ticket. Ticket 19 says so. This ticket did not edit either file.
- **This ticket's own summary is stale in one place.** Its list of statements still marked says the fake core "records every write with its outcome". That sentence was never marked in the specification, so it was not put. What was marked beside it, that the record includes discarded writes, is statement 17.
- **The sentence on episode accounting** beside the shutdown-logging statement ("One occurrence is answered by one of the two rules that count it, never both") restates unmarked rules and was not put on its own (round 1, conformance finding 2).
- **Text elsewhere that restates what open question 26 said before.** The dated notes cover only places that say "Derived". A search for the old wording found two more. Ticket 03 (a configurable wait at shutdown) says "the batch in hand is finished today whatever its length". That is still true of the rules, but ticket 03 does not say that the wait is now settled as bounded, and this ticket did not edit it: the maintainer's instruction covered the "Derived" notes only. Research 16 says, under K6, that "the batch in hand is finished" is the settled part of open question 26; the dated note at the head of that file gives what is settled now. Dealt with for ticket 03 on 2026-11-26: the maintainer asked for a dated note there (round 20).
- **Ticket 08 has no pointer to round 15.** The forked-child question there was put with "what follows is for ticket 08", and the maintainer answered "Meant to be recorded". Ticket 08 was not edited. Dealt with on 2026-11-26: the maintainer asked for a dated note there (round 20).
- **Statement 36 and the bound.** "The stop is the data writer's own act" was confirmed in round 12, before rounds 16 and 19 settled that the end of establish returns at the bound. Whether anything may stop the data writer from outside at the bound is part of what open question 26 asks.
- **"Slot" has no glossary entry, and the guarantee `LatestValuePerKey` keeps its name** though its text now says "one row per slot".
- **Test doubles inside the client's own tests** are outside the specification. The maintainer's aside in round 3 calls them "more nuanced and situational".
- **The record cannot be checked against the dialog**, and the research quotations were not checked again against the web, as said under the reviews.

From the research merged on 2026-11-24 and 2026-11-25:

- **No rule says what a failed purge does** (research 12).
- **Research 02** says the fake core's flag lets a test assert that no write named a tenant for a tenant-free table. As confirmed in 18b, the flag covers accepted writes only.
- **13a, a worker started as a new program.** Whether it is a forked child stays unsaid. Research 17 does not help: every fork case it records is a fork that inherits memory. DuckDB's tests call `fork()`, and the report on the Python client uses "the default fork start method".
- **13a, the refusal at any location** is wider than DuckDB's own rule would require: research 17 records that rule as "per file and per process". The refusal is the specification's own choice, and the maintainer's answer to 13a rested on collection and on keeping things simple. DuckDB is a leaning, not a decision.
- **A full disk can end the process instead of failing a store.** Research 17 infers from source that in DuckDB's opt-in memory-mapped mode, on ext4 at Linux v7.3, a write into an unallocated page on a full filesystem raises `SIGBUS`, whose default action ends the process; the host application can change that. That would be a kill, which `KilledProcessLosesUncounted` covers, and not a failed store counted under statement 28. The link to statement 28 is the agent's reading.
- **A purge may not give disk space back.** Research 17 records of DuckDB that "Free blocks inside the file stay allocated on the default path", that a checkpoint truncates free blocks off the end of the file, and that punching holes over freed blocks is an option that is off by default. That it bears on statement 30 and on open question 8 is the agent's reading. Open question 8 was not edited.
- **The engine facts in rounds 15, 16 and 19** rest on DuckDB, which is a leaning. If the leaning changes, those sentences in the questions carry no weight; no answer rests on them alone.

#### Acceptance

The list above is ticked. On two of its lines:

- "A corrected statement is rewritten as the maintainer answered": no statement was corrected to a different behaviour. The two rewordings from "key" to "slot" were chosen by the maintainer in round 19 and change no rule.
- "No statement is confirmed by the agent, and no existing open question is resolved": open questions 16 and 26 each gained settled parts, each by an explicit choice of the maintainer's (statement 6's follow-up; statement 38's follow-up, round 16 and round 19). Both questions stay open.

The diff against main touches nothing under `crates/`, `fuzz/`, `scripts/` or `tests/`. Nothing was pushed.

### After the hand-back

Added on 2026-11-26, after the hand-back above was committed (`7712f14`). The session that handed the work back put two questions to the maintainer in prose: what open question 26 should carry of their aim on structured concurrency, and whether tickets 03 and 08 should get a pointer note. The maintainer asked for them to be put as a dialog, with enough context for each decision. They were put as three questions, one statement each, with no recommended choice. Each choice carried a preview of the text it would leave: for open question 26, the settled part of the question as it would read; for tickets 03 and 08, the note, or the sentences that would stay without one.

#### Round 20: the paraphrase in open question 26, and notes in tickets 03 and 08

**The paraphrase in open question 26.** "Open question 26 in the specification carries one sentence that paraphrases you: "The maintainer still wants the ideals of structured concurrency followed in the general case, with this as the exception." Your typed words in round 19 were: "We do still want to follow, in the general case, the ideals of structured concurrency." I then wrote that I would record that "in your words, as the general aim to which this is the exception", and you chose "Yes, option 1". Ticket 11 has your words; the specification has my paraphrase, which you had not seen. What should open question 26 carry?"

The choices, in the agent's wording:

- "Keep the paraphrase": "The sentence stays as it is. The specification states your aim in my wording, which you have now seen. Only ticket 11 changes, to record this answer."
- "Quote my words": "The sentence is replaced by your typed words in quotation marks, the way open question 30 quotes your leaning. A second, short sentence of mine says the return at the bound is the exception to it."
- "Remove it": "The sentence leaves the open question. Your aim stays in ticket 11 only (round 19 and the hand-back). Somebody who decides open question 26 from the specification alone will not see it."

Answer: "Keep the paraphrase"

**A note in ticket 03.** "Ticket 03 (propose a configurable wait at shutdown) says the specification proposes that "the batch the data writer has in hand is finished", and asks for "the longest the end of establish can take, given that the batch in hand is finished today whatever its length". That is still what the rules do. It does not say what you settled in rounds 16 and 19: the wait for the batch in hand is bounded, and the end of establish returns at the bound even if that batch is unfinished. Ticket 03 does list open question 26 among the questions it bears on, and question 26 now states the settled parts. Your housekeeping instruction covered notes about "Derived" statements, so I left ticket 03 alone. Should ticket 03 get one dated note?"

The choices, in the agent's wording:

- "Add a dated note": "One note at the head of ticket 03, like the thirteen notes already added elsewhere. No other text in ticket 03 changes. The open point in ticket 11's hand-back is marked as dealt with."
- "Leave it alone": "Ticket 03 is not edited. Whoever picks it up learns of the bound from open question 26, which the ticket already names, or from the open point in ticket 11's hand-back. The ticket's own sentence stays without a pointer."

Answer: "Add a dated note"

**A note in ticket 08.** "Ticket 08 (propose fork and multi-process support) has a paragraph on ticket 16's findings. It says of the question "is a forked child's copy of a confluence one that has turned the client off, or one whose writes were meant to be recorded?": "The maintainer left it open on 2026-11-24." On 2026-11-25, in ticket 11 round 15, you answered it: "Meant to be recorded", an option that read "A forked child's writes were meant to be recorded, and are lost for now because there is no fork support yet. … 14c and 15 stay confirmed; what follows is for ticket 08." Ticket 08 does not have that answer, and I left it alone for the same reason as ticket 03. Should ticket 08 get one dated note?"

The choices, in the agent's wording:

- "Add a dated note": "One note at the head of ticket 08. The paragraph that says you left the question open is not reworded; the note says what happened since. The open point in ticket 11's hand-back is marked as dealt with."
- "Leave it alone": "Ticket 08 is not edited. It keeps saying you left the question open. Your answer is recorded in ticket 11 only, and the open point stays in ticket 11's hand-back for whoever picks up ticket 08."

Answer: "Add a dated note"

#### What round 20 changed

- **The specification and the handbook: nothing.** Open question 26 keeps its sentence.
- **Tickets 03 and 08** each gained one dated note below the title, in the words the chosen preview showed. No other text in them changed. With the thirteen notes of `3be791c`, fifteen other files now carry a note from this ticket.
- **This ticket:** this section, and three sentences in the hand-back above that say what round 20 dealt with (the line on the maintainer's aim, and the open points on ticket 03 and ticket 08). Research 16's sentence under K6 is unchanged; the note at the head of that file already covers it.

No adversarial review ran on round 20: both key moments had used their two rounds, and the change is two notes and this record.

#### Gates after the hand-back

- `7712f14`, the hand-back's last commit: `just check` ended `All checks passed and the worktree is unchanged.`

The gate on the commit that adds this section is reported in the session, since a commit cannot quote its own gate. The diff against main still touches nothing under `crates/`, `fuzz/`, `scripts/` or `tests/`. Nothing was pushed.
