# 42: Draft the MVP decision record

**Status:** waits on the maintainer's approval of the text, and then on merge to main. Planning stays blocked until both

**Blocked by:** ticket 41. This is the last ticket before MVP planning.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort. It needs `AskUserQuestion`.

**What to build:** A decision record, for the maintainer's approval, that adopts the MVP's part of the specification and authorises code for it, with the repository changes that must land beside it. Until the maintainer approves the text and it is merged to main, it adopts nothing and authorises nothing.

**Questions it owns:** none in the specification. The record answers the two Product entries on `docs/project/open-decisions.md`, for the MVP: how the client reports its own failures, and how it behaves when the host forks.

**Read first:** the specification after ticket 41; the hand-backs of tickets 38 to 41, 43 and 45; `CONTEXT.md`, "The pre-MVP tickets"; decisions 0003 to 0007 and `docs/decisions/README.md`; and the `review-docs` skill.

**The record says:**

- what the MVP is and the exact check that shows it is done, from the maintainer's answers and ticket 40;
- which rules and surfaces of the specification are adopted, by name, and which are not;
- which open questions keep their "Until decided" behaviour for the MVP, and which wait until after it;
- the process model, and the storage engine with how it is linked and why, from ticket 39;
- the Python row shape and the value rules, from ticket 38;
- the hand-over's format and protocol, what it says about its producer, and what the test receiver must do, from tickets 40, 43 and 45;
- what code is authorised and in which crates, and which dependencies are expected. Each dependency still needs its reason in the manifest, under decision 0005;
- any platform in decision 0007 that the engine puts at risk, and what happens to it;
- the costs, and what would reopen the decision.

It adds no choice of its own. Anything it needs that no one has answered goes to the maintainer.

**Changes that land with it:**

- `AGENTS.md`: the scaffold description, the rule that the design is undecided, and the statements that no code implements the specification. The new text allows what the record adopts and nothing more, and keeps what is still true: until code lands, the repository is a scaffold and no code implements the specification. The shared validator still requires the file to name `docs/specs/`.
- `docs/project/open-decisions.md`: remove or narrow the two Product entries, as the maintainer approves, and correct the paragraph beneath them.
- `docs/decisions/README.md` and `docs/manifest.yml`: the new record, at the next free number.
- The specification's Status header, `docs/how-to/work-with-the-specs.md`, `docs/project/purpose-and-scope.md`, `docs/project/glossary.md` and `docs/project/repository-map.md`, wherever they say that nothing is adopted or say something the record changes. Decision 0007 too, if the record changes what happens to one of its targets.

**Approval:** Put the record's decision section and the new `AGENTS.md` text to the maintainer, whole, in plain language. Record the answer verbatim. If they ask for changes, make them, have both reviewers read what changed, and ask again. Pushing, opening a pull request and merging each need their own authorisation.

**Out of scope:** the build plan and its tickets; any code, dependency or test; behaviour after the MVP; a release.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before the text is put to the maintainer for approval. Request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. Does the record adopt or authorise anything the maintainer did not answer?
2. Read with the new `AGENTS.md`, could an agent claim permission to build something outside the MVP, or be refused permission to build something inside it?
3. Does any page still say that nothing is adopted, or describe something the record changed?
4. With this merged, what decision would still block someone from planning the MVP build?

**Acceptance criteria:**

- [ ] The record names what is adopted, what is not, and what code it authorises
- [ ] Every statement in it traces to a recorded answer or an existing decision
- [ ] `AGENTS.md`, the register, the decision index, the manifest and the handbook agree with it
- [ ] The maintainer's approval is recorded verbatim. Until it is, this box stays open and the status says the ticket waits on approval. Planning stays blocked until the record is also merged to main
- [ ] `just check-docs`, `just check-agents`, `just check-specs` and `just analyse-specs` pass, and `just check` ends green
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] No code is added
