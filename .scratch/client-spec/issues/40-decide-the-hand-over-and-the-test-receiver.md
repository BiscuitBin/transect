# 40: Decide the hand-over and the test receiver

**Status:** waiting on ticket 39

**Blocked by:** ticket 39, which decides which process pushes and what a run's database is, and through it ticket 38, which decides what a row holds.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort. It needs `AskUserQuestion`.

**What to build:** The maintainer decides what the client sends, how it sends it, what confirms it, and what the minimal test receiver must do to show that the MVP works. The specification carries the client's side as rules.

**Questions it owns:**

- Open question 15: the form of the hand-over.
- Open question 20: the rest of what makes a declaration valid. The names the client's own fields take follow the hand-over, and case may follow the engine.
- Open question 25: whether a hand-over carries the stored position.
- With no number today: when a push happens and what runs it; retries; how a failed push is reported; and what the test receiver must do.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets", "Worked hand-over examples" and "What is transmitted".
- The hand-backs of tickets 38 and 39.
- `research/12-hand-over-confirmation-and-purge.md`, "Verdicts" and "What the findings bear on"; `research/21-what-makes-a-declaration-valid.md`; `research/29-columnar-compression-of-time-series-tables.md`, "Bearing on open question 15"; `research/31-how-an-application-and-its-components-identify-themselves.md`, "`surface HandOver`"; and `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`, section 8.2.
- Decision 0005, which bans `openssl-sys`, and `docs/project/purpose-and-scope.md`, which says this repository provides no server.

**What to put to the maintainer, in this order:**

1. **Format and protocol.** Compare at least a plain text format, a columnar format and the stored files themselves, over HTTP unless there is a reason not to. Prefer what keeps the test receiver small and a later real collector possible. Say what each adds as a dependency. Say whether the MVP needs authentication or TLS, or only talks to a receiver on the same machine. Say how the host names the receiver, and what establish does when it names none or the receiver cannot be reached.
2. **Confirmation.** What the receiver answers, and what it must have done first. Whether the hand-over carries the stored position. What the client does with a partial confirmation, one above the stored position, and one for a run it does not know. What a hand-over carries as `last_position` for a run whose process was killed, when the process that pushes it never knew the highest position assigned.
3. **When and how it pushes.** What starts a push, how large one may be, and whether a push happens at the end of establish, within ticket 39's limit. Which thread runs it, so that a slow receiver never stops rows being stored and never blocks a write.
4. **Failures.** The time limit on one attempt, how retries are spaced, and what happens when the receiver refuses the same data every time. How the host learns that pushes are failing: today no counter and no log record covers it.
5. **Repeats.** A lost confirmation means the same rows are sent again. What the receiver uses to recognise them.
6. **Names.** What is left of open question 20: the length limit and its unit, whether case is folded, the rest of the grammar, the reserved words, and the names of the client's own fields.
7. **The test receiver.** Where it lives, such as a test fixture that is never published. How it can be told to be down, slow, to refuse, and to lose a confirmation. What it records, so that a test can compare every row written with the rows confirmed and the losses counted. What exact check shows that the MVP is done.

A hand-over names its run and nothing else about its producer. Put as one choice whether that is enough for the MVP, with the task's id as an ordinary column. If it is not, that is a new gap: it becomes an open question with a ticket that owns it, as `CONTEXT.md` says, and planning stays blocked until then.

**What the specification must hold afterwards:** rules for starting a push, its success and its failure; what a failed push counts and logs; and every refusal open question 20 settles. The format, the protocol and what the receiver must do are recorded in this ticket's hand-back for ticket 42.

**Out of scope:** a real collector, object storage and compaction; compression beyond what the chosen format does by default; a producer identity scheme; building the receiver.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the answers are recorded and before the specification changes, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. Trace a receiver that is down and returns, one that stores rows and then loses the confirmation, and one that always refuses. Is any row purged before it is confirmed, or not recognisable as a repeat?
2. Can a slow or dead receiver block a write, stop storing, or hold up the end of establish past its limit?
3. Could someone build the client and the receiver apart, from the text alone, and have them work together?
4. Could the MVP's done check pass while rows are missing?
5. Does every change match a recorded answer, and is anything filled in marked "Derived"?

**Acceptance criteria:**

- [ ] Every owned question is answered by the maintainer, verbatim in the hand-back
- [ ] The hand-back gives one worked example of a push, its confirmation, and a repeat after a lost confirmation
- [ ] The hand-back states what the test receiver must do, and the exact check that shows the MVP is done
- [ ] The rules model pushes, failed pushes, what a failed push counts and logs, and every refusal of a declaration, and the invariants and surfaces agree with them
- [ ] The glossary, the count of open questions and every comment that cites a removed question are updated
- [ ] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [ ] Neon and Astra both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] No code and no dependency is added
