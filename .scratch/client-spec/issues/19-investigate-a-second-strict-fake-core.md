# 19: Investigate a second, strict fake core

**What to build:** The maintainer can decide whether the client offers a second fake core that is strict, beside the one the specification describes today, and how such a fake would look in the Rust client and in the Python client. This ticket delivers findings and the options they leave. It chooses none of them, resolves no open question, does not edit the specification and adds no code.

The maintainer raised this on 2026-11-25, while confirming in ticket 11 that the fake core applies the same declaration, row and tenant rules as the production core. Their words, verbatim, from ticket 11's hand-back (round 14, statement 9a):

> Overal I think option 1, So that it provides users a way to experience a production-like experience and the ability to test more easily. Kind of similar to Prometheus client, where you can do assertions against statistics or something that are collected.
> That said, I think that there is value in maybe providing two different fakes. One that is more production-like in that it never raises, never causes trouble for the consumer and only collects statistics and other information that we talked about. But then on the other hand, I think that there should also be another fake that is very strict. Provided improperly formatted data or something that's unexpected, it will raise an error in place. It will return an error in place. This might be weirder or more tricky for the Rust client, given the requirements around return types and errors, and given that we don't want to do a panic or anything like that. But for the Python client, it would be easier. Something to consider and investigate further. I would probably investigate this further in a follow-up ticket. That said, it sounds like the more production-like, non-strict fake can go ahead and be confirmed.

Option 1 was "It stands": the confirmation of the fake core the specification describes. Asked how the strict fake should be carried, the maintainer chose "Follow-up ticket" over a new open question in the specification. This is that ticket. Nothing about a strict fake is decided, and the specification says nothing of one.

What the specification proposes today. Check each against `docs/specs/transect-client.allium` before relying on it, since this list may be stale:

- **One fake core.** A test establishes a fake core on a confluence (`EstablishFakeCore`). It applies the same declaration, row and tenant rules as the production core, the maximum row size included. It has no location, no data writer, no local databases and no queue bound.
- **It records, and nothing fails.** A fake core records every write made while it is in force, with its outcome (`FakeCoreRecordsWrite`, `RecordedWrite`, the surface `FakeCoreRecords`). Under a fake core, which has no queue bound, a write's outcome is one of: accepted, refused as invalid or as oversize, or discarded because establish was closing or the handle's block had ended (`WriteOutcome`). Each recorded write also says whether it dropped a tenant.
- **A write never fails, never blocks and returns nothing**, under a fake core as in production. A test learns what happened by reading the record and the counters afterwards.

What to investigate:

- **What "strict" would cover.** The maintainer named "improperly formatted data or something that's unexpected". List each outcome a write can have today and each thing the record flags, and report for each whether a strict fake could fail on it in place and what a test would gain or lose: a row that does not fit its table, a row that is too large, a tenant named for a tenant-free table, a write through a handle whose block has ended, a write while establish is ending, and a write with no establish in force.
- **How failing in place could be expressed in each language.** In Python a strict fake could raise. In Rust a write returns nothing today, and the maintainer does not want a panic. Report the forms other libraries use, each with its stated why and its costs, and what each would do to the client's API: for example a second method that returns a result beside the one that returns nothing, a strict fake that returns an error through the same call, or assertions run over the record after the fact. These are examples to examine, not a list to choose from.
- **One behaviour for both clients.** The standing guidance is one behaviour for Rust and Python. Report whether a strict fake can be the same in both, and what differs if it cannot.
- **Its relation to what is settled.** A write never fails and never blocks. Say plainly how a fake that fails in place stands beside that promise, which is made for the serving path: whether it is an exception for tests only, and whether a test written against a strict fake could then pass or fail differently from production.
- **One fake with a strict option, or two fakes.** The maintainer spoke of "two different fakes". Report what each form costs, including how each would sit with the confirmed statements about the fake core, and choose neither.

Where to start, and what it does not cover:

- `research/16-client-shape-and-failure-posture.md`, sections T1 to T10 and stated behaviour 5, surveys ten test fakes. None promises to apply the real backend's rules, and three depart from production on purpose. pytest raises on a log record that fails to format, where production prints and carries on, and its maintainer gave the reason: "during tests, it is better not to skip over such mistakes, but propagate them to the user." `tracing-mock` panics on a mismatch. Section E9 records `cadence`, which keeps a `try_send` that returns a `Result` beside a `send` that returns nothing.
- That file did not ask the question this ticket asks. For each fake it records whether it shows drops and where it departs from production, which is where the examples above come from. It did not compare the forms a report in place can take in Rust and in Python, weigh their costs for this client, or compare what Rust users and Python users expect of a test fake. The maintainer's comparison with the Prometheus client's assertions on collected values has not been checked.
- The maintainer's aside in ticket 11 (round 3) bears on this: the confirmed statements are "probably correct" for "any fakes that we would provide to the user of the client", and "more nuanced and situational" for the client's own internal tests. This ticket is about a fake given to the client's users.

Related open questions, by number and gist. Do not resolve them:

- 23: whether a fake core may be established on a confluence a forked child inherited.
- 24: what happens to a write that names a table declared against a different confluence from its handle's.

**Research file:** `research/19-a-second-strict-fake-core.md`, created by the agent that works this ticket. `CONTEXT.md` does not list it in its table of research files, because this ticket was written after that table: raise that with the maintainer and do not edit `CONTEXT.md`. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: before any fit verdict or option is written; and before hand-back. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the library's own authors?
2. Does the file report options and their costs, or does it choose one, sketch an API as if adopted, or imply that a strict fake has been decided?
3. Does each fit argument say which constraint this client does not share: that a write never fails and never blocks, that a write returns nothing, and that one behaviour serves Rust and Python?
4. Is the maintainer's reluctance to panic in Rust, or their comparison with the Prometheus client, used as a decision or a checked fact when it is neither?

**External precondition:** Web research must be authorised for this ticket before it starts.

**Blocked by:** ticket 11, which confirms the statements about the fake core the specification describes today.

**Status:** ready-for-agent

- [ ] Each outcome a write can have, and each thing the record flags, is reported with what a strict fake could do with it in place and what a test would gain or lose
- [ ] The forms other libraries use for a test fake that fails in place are reported for Rust and for Python, each with its authors' stated why, its costs and its fit, or with "No stated rationale found"
- [ ] The file says how a strict fake stands beside the promise that a write never fails and never blocks, and whether it can be one behaviour for both clients
- [ ] The file reports options and chooses none; the specification is not edited, and no open question is resolved
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No code is added
