# 28: Research how other languages reach a Rust core

**Status:** ready-for-agent

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see the routes by which a client in another language can reuse a Rust core, what projects with a Rust core and clients in several languages chose, and why, before a third host language is considered. This ticket delivers findings. It recommends no route, names no next language, does not edit the specification and adds no code.

The maintainer wrote the idea down on 2026-12-02, in `notes.md` at the repository root, as text that was never committed and is no longer there, so the second paragraph of its first note is quoted here in full, as written; its "Also" follows the paragraph ticket 27 quotes, on why the core is in Rust: "Also, building the core in rust will allow us to reuse it across other languages."

Where this sits. The specification proposes, under "Scope", one behaviour for the Rust client and the Python client, and names the two where they differ, such as a block that is a `with` statement in Python and a guard or a closure scope in Rust. It says nothing about a third language, and its "Excludes" block does not mention one.

What the repository says today. Check each before relying on it:

- **Three crates, one direction.** `transectpy` depends on `transect`, which depends on `libtransect`; PyO3 appears only in `crates/transectpy`; behaviour lives in the core, and a binding translates it (decision 0003). Under "What would reopen this", that decision says: "A third host language, which would add a sibling of `transectpy` rather than change the direction."
- **One version.** Every crate and the wheel share one version (decision 0006). Under "What would reopen this", it names "A crate with an independent consumer and release rhythm, such as a core used by another product."
- **Unsafe code and panics.** Unsafe code is forbidden in every crate, and the panic family is rejected outside tests, through the lint tables (decision 0004).
- **One behaviour for Rust and Python.** It is standing guidance from the maintainer (`CONTEXT.md`, "Standing guidance from the maintainer").
- **The brief.** `rough_ideas.md` says "Python is the first target; other languages follow", and lists, in the paragraph of "Open questions" that begins "Not yet discussed": "how other languages share the Rust core (bindings versus thin clients that write the log format)".

What to investigate:

- **The routes.** At least these four: a binding crate per language, as decision 0003 foresees; a C ABI that each language calls through its own foreign-function interface; a tool that generates bindings for several languages from one description; and a thin client in each language that works without the core, which the brief calls "thin clients that write the log format". The brief was written before the specification, which names no log format. Add any other route the sources show.
- **What comparable projects chose.** Projects with a core in Rust, or in another compiled language, and clients in several languages: which route each took, whether it changed route later, and the stated why.
- **What each route costs.** As the sources state it: keeping one behaviour across languages; packaging and distribution per language and per target; how each language's threading and async model meets the core's, and what the core must not assume; errors and panics at the boundary, and where a route meets the ban on unsafe code, given decision 0004; and versioning, given decision 0006.
- **What a route asks of the core.** Whether any route constrains the core's own interface, or that of the Rust client through which decision 0003 has a binding reach the core, such as a C-compatible surface or no generics at the boundary, so that the constraint is known before the core is designed. Report it. Do not propose an interface.
- **A thin client that skips the core.** What is known about clients that reimplement a format instead of binding a core: the stated why of the projects that chose it, what they say it gave them, where behaviour drifted, and what the projects did about it.

Where to start: decision 0003 and decision 0006 under `docs/decisions/`, each under "What would reopen this", and decision 0004 under "Decision". `rough_ideas.md`, "Open questions", the paragraph that begins "Not yet discussed". On one behaviour for two clients: `research/19-a-second-strict-fake-core.md` and `research/22-a-client-handle-shared-between-threads-or-tasks.md`, each under "One behaviour for both clients", and `research/16-client-shape-and-failure-posture.md`: under "Fit", constraint K1 and "Guard values and closure scopes (D1 to D4)", and under "Verdicts on the agent's claims", "Claim 2: the scoping claim".

Related open questions: none, at the time of writing. No open question in the specification and no entry on `docs/project/open-decisions.md` is about a third host language, and this ticket invents none; check both before relying on that. Decisions 0003 and 0006 each name a condition that would reopen them; the research file says what the findings bear on for each, and reopens neither.

**Research file:** `research/28-how-other-languages-reach-a-rust-core.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs. A fit that rests on an Inferred step only informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the project's own authors?
2. Is a project's route given as its current one without a source read now, or a change of route missed?
3. Does each fit argument face the differences: a library inside the host's process, a write that never fails and never blocks, one behaviour for Rust and Python, which the guidance does not extend to a third language, one version for every crate, and unsafe code forbidden in every crate?
4. Does the file recommend or imply a route, a next language or an interface for the core or for the Rust client?

- [ ] Each route, what comparable projects chose, what each route costs, what it asks of the core and the thin client that skips the core are each covered, each comparable with every field under "Citing a comparable" in `CONTEXT.md`
- [ ] At least one comparable that chose otherwise, a client written again in each language among them, is recorded with its why, and so is each change of route that was found
- [ ] Each claim only a measurement could settle is listed as a follow-up, with what would be measured and on what data; none is measured here
- [ ] The file says what the findings bear on for decisions 0003 and 0006, reopens neither, and recommends no route and no next language
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
