# 32: Propose how third-party libraries declare tables

**Status:** ready-for-agent

**Blocked by:** ticket 26, whose answers this ticket starts from. It is written on ticket 26's branch and can start once that branch is merged.

**External precondition:** Web research must be authorised in the session that picks this up, if the proposal leans on another system. Without it, the proposal cites no comparable.

**What to build:** The maintainer can see how third-party libraries would declare tables in this client, how the specification would model it, and what the interface would look like in practice, before deciding any of it. This ticket delivers a proposal and a throwaway sketch. It decides nothing, closes no open question, and adds no code to the crates.

Where this comes from. In ticket 26, on 2026-12-04, the maintainer answered that third-party libraries, as well as the host application's own code, are expected to declare tables (ticket 26's hand-back, answer 24), and chose to record it in the specification and in `CONTEXT.md` (answer 26). With that answer they added a note, quoted in full as written: "I'd also like you to create a ticket to consider what this would look like internally, how we model it, as well as what the interface would look like (e.g. sketch out a prototype of what this would look like in practice). /to-tickets".

What the specification says today, at the commit that adds this ticket. Check each against `docs/specs/transect-client.allium` before relying on it:

- **Who declares.** The comment over `surface Declaring`: "The developer, at global scope. Third-party libraries, as well as the host application's own code, are expected to declare tables." The rules have one actor, `DeveloperDeclaresTable(developer, confluence, definition)`, and do not say how a library reaches a confluence it did not create.
- **Namespaces.** Every table belongs to exactly one namespace, which its declaration names, with no default; within a confluence a table is known by its namespace and name (the comment above `DeclareTable`, from ticket 26's answers 22 and 25). What a namespace promises beyond a name is open question 9.
- **Refusals.** A declaration that conflicts with an earlier one is refused loudly, and open question 20 settles further causes of refusal that the rules do not model yet. Whether a declaration refused while a run is in force should fail loudly is open question 36, which notes that "the reasons it set aside for resting on them may bear on this".
- **One behaviour for Rust and Python** (`CONTEXT.md`, standing guidance).

What the proposal covers. It sets out options for each question below, with what each costs, and recommends none unless the maintainer asks for a recommendation:

- *Reaching the confluence.* How a library's code finds the confluence its host created, or declares without one, and what happens when it declares before the host has created one or established a run.
- *Modelling it.* What, if anything, the specification would add for a library: an actor, an event, a field on a table, or nothing. The proposal shows each as the text it would leave in the specification. It does not edit the specification.
- *Names.* How two libraries, or a library and its host, avoid declaring the same namespace and name, given that every declaration names its namespace and there is no default. How this meets open question 9, and ticket 31's question of how a producer identifies itself, if ticket 31 has been worked; if not, the proposal says so.
- *Refusals.* What a library's declaration that is refused does to the host, under today's interim of open question 36, and what each option would change if open question 36 were decided either way. The proposal answers no open question.
- *Tests.* How a library tests its own declarations, and how a host's tests meet them, with the fake reporter.
- *The interface.* What a library author writes, in Rust and in Python, shown in the sketch below.

The sketch. A throwaway sketch in `.scratch/prototype-libraries/`, laid out as `.scratch/prototype-confluence/` is: a `README.md` that says what the sketch claims, what it does not, and where its claims end, and a few files that show a library and a host using it. `AGENTS.md` lets a design be proposed only in the specification under `docs/specs/`. `.scratch/prototype-confluence/` is kept by the maintainer's explicit exception to that rule, and this sketch stands on the same footing, by the note quoted above. Before writing it, confirm with the maintainer that the exception covers it. The sketch builds nothing, is imported by nothing, and is not tested. Where it disagrees with the specification, the specification wins.

The rules:

- Nothing open is closed, and the agent answers no question for the maintainer.
- A comparable informs a proposal unless its own authors' stated reason, and an argument that the reason fits this client, are written down beside it (`CONTEXT.md`, "Citing a comparable"). A fit that rests on an Inferred step only informs. The research file, if any, is `research/32-how-third-party-libraries-declare-tables.md`.
- No code in the crates, no type, no trait, no dependency and no decision record.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at one key moment: before hand-back. If the proposal cites another system, a reviewer with the sources lens reads its research file first. When this ticket was written, neither `REVIEW.md`'s table of lenses nor `CONTEXT.md`'s table of research files named it; ticket 26 put to the maintainer whether to add it. Questions to put to the reviewers:

1. Does the proposal choose, sketch or imply a design anywhere beyond the options it sets out and the sketch the maintainer allowed?
2. Is any open question answered, or any "Until decided" behaviour changed?
3. Does any text say "because" of a comparable whose stated reason and fit are not written down?
4. Does the sketch's `README.md` say what it claims and where its claims end, and does it agree with the specification where it claims anything?

- [ ] The proposal covers each question above, with options and costs, and recommends none unless asked
- [ ] The sketch is under `.scratch/prototype-libraries/`, with a `README.md`, and the maintainer confirmed the exception covers it
- [ ] Each comparable cited informs, unless its stated reason and fit are written down
- [ ] No open question is closed, and the specification is not edited
- [ ] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No code is added to the crates
