# 22: Research a client handle shared between threads or tasks

**What to build:** The maintainer can see what comparable libraries promise when one handle, logger, recorder or client is used from several threads or async tasks at once, and why, and what users of the Rust client and of the Python client would each expect, before deciding open question 27. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20, answering open question 27 with "Research first". The option read: "As the question asks: a follow-up ticket, written on this branch, searches prior art for asyncio tasks and Rust threads and tasks, and compares what Rust and Python users expect. The question and its interim stay as they are."

Open question 27, at the time of writing, by its gist: one client handle used from several threads or tasks at once. In its words: "May one client handle be used from several threads or tasks at once? Before deciding, search prior art, and weigh what users of the Rust client and users of the Python client would each expect. The research in .scratch/client-spec/research/16-client-shape-and-failure-posture.md informs this; it covers neither asyncio tasks nor that comparison. Until decided, a handle may be used from several threads or tasks at once." Check it against `docs/specs/transect-client.allium` before relying on it.

What the specification proposes today. Check each before relying on it:

- **A handle scopes one unit of work.** Application code opens a client handle for a request, a job or a task; it scopes a tenant binding and holds no rows (`ClientHandle`). It is a block: a `with` statement in Python, a guard or a closure scope in Rust (`surface Writing`).
- **Shared until decided.** `SharedHandle`: until open question 27 is decided, a handle may be used from several threads or tasks at once.
- **Writes never fail and never block** (`NeverFailsNeverBlocks`), and a write through a handle whose block has ended is discarded and counted (`DiscardWriteThroughClosedHandle`).

What to investigate:

- **Threads.** Whether comparable Rust and Python libraries let one handle or client be used from several threads at once, what they promise (`Send` and `Sync`, locks, thread-local state), and why.
- **Async tasks.** The same for asyncio tasks and for Rust async tasks: context variables, task-local state, guards held across an `.await`, and what a handle bound to a block does when a task outlives it.
- **A tenant binding.** How comparables carry a per-unit-of-work value, such as a tenant or a span, across threads and tasks, and what happens when a handle carrying one is shared.
- **What users of each expect.** Whether any primary source states what Rust users, or Python users, expect of such a handle. Research 19 (C7) found none for a library's test fake; say so plainly if none is found here either.
- **One behaviour for both clients.** The standing guidance is one behaviour for Rust and Python. Report whether one answer can be the same in both, and what differs if it cannot.

Where to start: `research/16-client-shape-and-failure-posture.md`, "What the findings bear on", under "A handle may be shared between threads" (T1's `Send + Sync` handle, the scope guards in A2 and A3, Clippy's lint on lock guards across `.await` in D3, Python's loggers in B1), and D4 on Python's `with` and `async with`. `research/19-a-second-strict-fake-core.md`, "One behaviour for both clients", on where a failure lands across threads and tasks.

Related open questions, by number and gist. Do not resolve them:

- 27: one client handle used from several threads or tasks at once.

**Research file:** `research/22-a-client-handle-shared-between-threads-or-tasks.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files does not list it, because this ticket was written after that table: raise that with the maintainer and do not edit `CONTEXT.md`. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the library's own authors?
2. Is anything said about what Rust or Python users expect given as a finding without a primary source?
3. Does each fit argument face the differences: a write never fails and never blocks, a handle carries a tenant binding, and one behaviour serves Rust and Python?
4. Does the file recommend or imply an answer to open question 27?

**External precondition:** Web research must be authorised in the session that picks this up.

**Blocked by:** None (can start immediately).

**Status:** ready-for-agent

- [ ] Threads, async tasks, a carried tenant binding and users' expectations are each covered for Rust and for Python, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [ ] At least one comparable that chose otherwise is recorded with its why
- [ ] The file says whether one answer can be the same in both clients, and what it bears on open question 27, and recommends no answer
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
