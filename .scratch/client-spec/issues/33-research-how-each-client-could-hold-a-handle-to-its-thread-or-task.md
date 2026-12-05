# 33: Research how each client could hold a handle to the thread or task that opened it

**Status:** ready-for-agent

**Blocked by:** ticket 26, whose answers this ticket starts from. It is written on ticket 26's branch and can start once that branch is merged.

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see how the Rust client and the Python client could each hold a caller to using a handle only on the thread or task that opened it, and how a Python write through a closed handle could raise, with what comparable systems do and why, before deciding open questions 27 and 37. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

Where this comes from. In ticket 26, on 2026-12-04, the maintainer decided open question 27's candidate: a handle is used only by the thread or task that opened it, the Python client states this in documentation and does not check it, and they count it as one behaviour for both clients (ticket 26's hand-back, answers 32, 34, 35 and 37). How the Rust client holds a caller to it was left open. They also settled that in the Python client a write through a handle whose block has ended raises, and left open which exception, whether the write is still counted, and what the Rust client does (answer 36, now open question 37). They first asked for research on Sentry and structlog while the question was open (answer 29), then narrowed this ticket's scope once a candidate was chosen (answer 38). Their note on answer 28, quoted in full as written: "i'm leaning this way because of the context management functionality. So you set the tenant key, for instance, and then all rights therein are associated with that tenant. That gets pretty complicated unless you're, you know, the consumer is using very strict structured concurrency. And that's not something that we can assume. For Python, it would be worth it to look at Sentry a bit more deeply, as well as structlog.  For Rust, for the Rust client, the answer may be different. I'm not sure.  It's possible that different languages may behave differently here." The tenant stays on the handle, passed explicitly, not ambient (answer 33).

What the specification says today. Check each against `docs/specs/transect-client.allium`:

- **`OneThreadOrTaskPerHandle`** on `surface Writing`, and open question 27, which asks how the Rust client holds a caller to the rule.
- **`NeverFailsNeverBlocks`**, whose one exception is settled in open question 37, and `DiscardWriteThroughClosedHandle`, the rule the interim keeps for both clients.

What to find, each with the system's own stated reason, under `CONTEXT.md`'s "Citing a comparable":

- *Rust.* How a library keeps a value to the thread or task that created it: `!Send` and `!Sync` types, closure scopes, `&mut self`, and the costs each brings for async runtimes (`tokio::spawn`, `spawn_local`). Research 22 read several of these (A1, A2, A4, A5, A7, C3); start from it and do not repeat it.
- *PyO3.* How a class exposed to Python can be kept to one thread, on the default and the free-threaded builds, and what happens when Python code breaks that. Research 22 did not survey this.
- *Python, use after close.* How comparables answer a call on an object whose block or scope has ended: raising (Trio, `asyncio.TaskGroup`, research 22's C4 and B6), ignoring (OpenTelemetry's ended span, C1) or something else, with which exception and whether it is counted.

The research file is `research/33-how-each-client-could-hold-a-handle-to-its-thread-or-task.md`. Its last section reports what the findings bear on in the specification and decides nothing.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the sources and reasoning lenses, at its two key moments for research. When this ticket was written, neither `REVIEW.md`'s table of lenses nor `CONTEXT.md`'s table of research files named it; ticket 26 put to the maintainer whether to add it.

- [ ] Each of the three parts above has findings, with stated reasons quoted and linked, or "No stated rationale found" with where was looked
- [ ] Each fit is "informs" unless a stated reason fits this client with no Inferred step
- [ ] The last section reports and recommends nothing
- [ ] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No code is added, and the specification is not edited
