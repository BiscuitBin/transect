# 21: Research what makes a declaration valid

**What to build:** The maintainer can see what comparable systems allow and refuse when a table, a metric or a schema is declared, and why, before deciding open question 20. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20, answering open question 20 with "Research first". The option read: "A follow-up ticket, written on this branch, researches validity rules in comparables, citing research 15's incidental evidence. The question and its interim stay as they are."

Open question 20, at the time of writing, by its gist: what makes a declaration valid. In its words: "What makes a declaration valid: which table, namespace and column names are allowed, which columns may form a keyed table's key and whether their order matters, and what happens to a column name that collides with a field the client adds? Until decided, the only declarations refused are one that omits the tenant scope and one that conflicts with an earlier one." Check it against `docs/specs/transect-client.allium` before relying on it.

What the specification proposes today. Check each before relying on it:

- **Two refusals only.** A declaration that omits the tenant scope, or repeats a namespace and name with any difference, fails loudly and changes nothing (`DeclareTable`, `LoudFailure`).
- **The key.** A keyed state table's key is a list of column names, compared as written, order included, until open question 20 is decided (`TableDefinition`).
- **Fields the client adds.** The hand-over carries, beside each row's values, its position, observed time, attribution and tenant (`surface HandOver`). Whether a declared column may share one of those names is part of open question 20.
- **Names.** Columns are known by their names, and carry no ids (decided in ticket 20). A table is known by its namespace and name, until open question 10 is decided.

What to investigate:

- **Names.** Which characters, lengths, cases and reserved words comparables allow in a table, namespace or column name, whether they compare names with case folded, and why.
- **Keys.** Which columns comparables allow in a key or an identifier, whether an optional or floating-point column may be one, whether order matters, and why.
- **Collisions.** What comparables do when a declared name collides with one the library or the store adds itself, and why.
- **When the check runs.** Whether each refuses an invalid declaration at declaration, at first use or downstream, and why. Declaring fails loudly here; whether that should hold for a table declared during a run is put to the maintainer separately in ticket 20.

Where to start: `research/15-table-definitions-over-time.md`, "Open question 20: what makes a declaration valid". It records incidental evidence only: four ways comparables treat an identical redeclaration; OpenTelemetry's case-insensitive instrument names; the Prometheus Python client's check against the suffixes it adds; Protocol Buffers' reserved names; and Iceberg's rule that float, double and optional fields cannot be identifier fields, with a stated reason for the optional ones only. None of it was surveyed for its why.

Related open questions, by number and gist. Say what the evidence bears on each. Do not resolve them:

- 20: what makes a declaration valid.
- 10: whether every table belongs to exactly one namespace, and whether there is a default namespace.

**Research file:** `research/21-what-makes-a-declaration-valid.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files does not list it, because this ticket was written after that table: raise that with the maintainer and do not edit `CONTEXT.md`. Follow "Citing a comparable" in `CONTEXT.md`: a comparable justifies only with a reason its authors stated and an argument that the reason fits this client; otherwise it informs.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the system's own authors?
2. Does each fit argument face the differences: a table here has typed and required columns, a keyed table's key identifies a slot, and the client adds fields of its own to each row it hands over?
3. Does the file recommend or imply an answer to open question 20 or 10?

**External precondition:** Web research must be authorised in the session that picks this up.

**Blocked by:** None (can start immediately).

**Status:** ready-for-agent

- [ ] Each comparable records every field under "Citing a comparable" in `CONTEXT.md`, with the stated why quoted and linked, or "No stated rationale found" with where was looked
- [ ] Names, keys, collisions and when the check runs are each covered, with at least one comparable that chose otherwise
- [ ] The file says what the evidence bears on open questions 20 and 10 and recommends an answer to neither
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
