# 24: Research names for core and confluence

**What to build:** The maintainer can see what comparable systems call the component this specification calls a core, and the object it calls a confluence, so that a new name for core, and perhaps for confluence, can be borrowed from prior art. This ticket delivers findings. It chooses no name, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20, answering open question 18. Asked what core should become, they chose "Name it later", with the note: "Do some research to see if there are similar components in prior art that we could borrow names from." On confluence they wrote: "the name is accurate, and I like it, but I'm open to alternatives", and chose "Keep, still open". Establish is final.

Open question 18, after ticket 20: "What is core renamed to, and is there a better name than confluence? Settled: establish is final, and core is renamed." Check it against `docs/specs/transect-client.allium` before relying on it.

What the two names stand for, from the specification's Vocabulary:

- **Core.** What establish gives a confluence for its duration: the production core, which stores rows through a data writer into local databases, or a fake core for tests, which records each write and its outcome. It is chosen at establish, one per run. "Core" already names the `libtransect` crate in this repository.
- **Confluence.** The object, created at global scope, that tables are declared against. Client handles are opened against it, and establish gives it a core.

What to investigate:

- **The component behind a facade.** What libraries with the same shape call the thing installed behind a global entry point for a duration, with a real and a test implementation: for example `log`'s logger, `metrics`' recorder, `tracing`'s subscriber and dispatch, OpenTelemetry's provider and SDK, and what Python's libraries call theirs.
- **The object things are declared against.** What comparables call the global object definitions are registered against: for example Prometheus's registry, OpenTelemetry's meter provider, and what schema-owning frameworks call theirs.
- **Each name's other meanings**, as research 16 did for the present names: trademarks, standard-library names and crates or packages of the same name in Rust and Python.

Where to start: `research/16-client-shape-and-failure-posture.md`, N1 to N3 (what confluence, establish and core already mean elsewhere), and A1 to A4, C1 to C3 and T1 to T10, which name the installed backends and test fakes of the facades it read.

Related open questions, by number and gist. Do not resolve them:

- 18: what core is renamed to, and whether there is a better name than confluence.

**Research file:** `research/24-names-for-core-and-confluence.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files does not list it, because this ticket was written after that table: raise that with the maintainer and do not edit `CONTEXT.md`. A name is not a behaviour, so "Citing a comparable" asks only for what each comparable calls the thing, checked from a primary source, and any stated reason its authors gave for the name.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at one key moment: before hand-back. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Questions to put to the reviewers:

1. Does each source show the name the file claims, at a named version?
2. Is each comparable's component really the same in kind: installed for a duration, with a real and a test implementation, or an object definitions are declared against?
3. Does the file choose or recommend a name?

**External precondition:** Web research must be authorised in the session that picks this up.

**Blocked by:** None (can start immediately).

**Status:** ready-for-agent

- [ ] The names comparables give each of the two components are listed, each checked from a primary source with its other meanings
- [ ] The file chooses no name, and open question 18 is still open
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
