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

**Status:** waiting on the maintainer

- [ ] Every statement marked "Derived" in the specification has been put to the maintainer, in plain language, with what the opposite answer would mean
- [ ] A confirmed statement loses its "Derived" marker and is otherwise unchanged
- [ ] A corrected statement is rewritten as the maintainer answered, with every rule, invariant and guarantee that depended on it brought into line
- [ ] A statement the maintainer calls undecided becomes an `open question`, with the interim behaviour stated if one holds
- [ ] No statement is confirmed by the agent, and no existing open question is resolved
- [ ] Handbook text that restates the specification (the glossary, the count of open questions, and the meaning of the "Derived" marker) is updated in the same change
- [ ] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [ ] The maintainer's answers are recorded verbatim in the hand-back before the first review; the adversarial review ran at each key moment as `REVIEW.md` says; and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No code is added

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
