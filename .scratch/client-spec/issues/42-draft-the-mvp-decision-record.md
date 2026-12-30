# 42: Draft the MVP decision record

**Status:** approved by the maintainer on 2026-12-18 UTC (2026-12-17, US Pacific); waits on merge to main. Product code stays blocked until then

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

- [x] The record names what is adopted, what is not, and what code it authorises
- [x] Every statement in it traces to a recorded answer or an existing decision
  - Two passages were put in no dialog: the reading rule, and the list under "Left to the build". The report marked both as new, and they rest on the approval itself ("Review")
- [x] `AGENTS.md`, the register, the decision index, the manifest and the handbook agree with it
- [x] The maintainer's approval is recorded verbatim. Until it is, this box stays open and the status says the ticket waits on approval. Planning stays blocked until the record is also merged to main
  - It came as a typed message, not through the dialog ("Approval"). In the same message the maintainer asked for the build to be planned now, which lifts the block for planning only. Product code still waits for the merge
- [x] `just check-docs`, `just check-agents`, `just check-specs` and `just analyse-specs` pass, and `just check` ends green
- [x] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
  - Both reviewed in two rounds. Eleven edits made after the second round were read by no reviewer ("Review"). The report marked each, and the approval names the plan as that report presented it
- [x] No code is added

## Hand-back

### The questions and the maintainer's answers, verbatim

"(Recommended)" is part of the label the maintainer was shown. The brief asks for each option to carry a `preview`. The first dialog was sent that way and refused: "Only an option's label and description are shown here, not previews." Nothing reached the maintainer from that call. So each description opens with the record text the option leaves, as in tickets 41 and 45, and the longer texts were shown in full in the message above the dialog.

Before the first dialog, Astra (Codex) and Neon (`agy`, fenced) gave neutral advice on the unanswered points, as the standing note on unclear decisions asks.

#### Dialog answered 2026-12-16 00:23 UTC

**Derived.** What standing should "Derived" statements have once the MVP record adopts the rules? They fill in details that follow from your answers but were never put to you. About 215 lines of the specification still carry the marker, and so do parts of the ticket hand-backs. Today the handbook says to confirm each one before building on it, which would block the build. You chose on 2026-12-12 to see "Only the risky ones", and those are confirmed. This has to be settled before the record can be approved. Astra and Neon both advise the first option.

- Answer: "Working defaults (Recommended)"
- The option's description: Text: "A Derived statement is a working default. The build follows it, and may change one only if that leaves the maintainer's answers, which rows are accepted, lost or counted, the file, the request and the Python API as they are. Anything else goes to the maintainer first." This fits your choice to see only the risky ones. Cost: you may learn of a small internal change from the diff.

**Names.** Who settles the public Python names, and when? Every preview so far called its names placeholders: Config, Production, Fake, get_client, time_series, keyed_state, the setting names, the logger's name and the log fields. Confluence, establish, reporter and ClientClosedError are already final and are not being reopened. The spellings can wait, but the record must say who decides. Astra and Neon both advise the first option.

- Answer: "One proposal, you approve (Recommended)"
- The option's description: Text: "The build first proposes the whole public API as the stub, checked with mypy and pyright. The maintainer approves it before any public name is built." You judge real signatures once, together. Cost: one more approval before most of the Python code.

**Host name.** How should the client find the host name it sends with each file? You chose to detect it by default. Rust's standard library has no stable call for it, so ticket 43 left this record to name a dependency or another way. Read in source, not run: the rustix crate, version 1.1.6, offers the host name through a safe call. Research 34 lists it among the crates DuckDB's crate already brings in. Astra would use a small dedicated crate, Neon would use rustix.

- Answer: "Check prior art. What do other similar systems, clients, and frameworks do?"
- It was put again, with what the check found, in a later dialog below.

**Platforms.** What should decision 0007 say about the three platforms the MVP does not need? You answered that the MVP needs Apple silicon macOS and glibc Linux on x86_64 and ARM, and that Alpine (musl) waits until after it. Decision 0007 still lists Intel macOS and two musl targets as intended to ship. Read in DuckDB's documentation, by research 34: 2.0 marks Intel macOS as deprecated, and 2.1 drops it. Neon would drop Intel macOS now, Astra would let all three wait.

- Answer: "Drop Intel, musl waits (Recommended)"
- The option's description: Text: "After the MVP: musl Linux on x86_64 and aarch64. Dropped: x86_64 macOS." Matches your answer that only Apple silicon is needed on macOS, and DuckDB is about to drop Intel anyway. Cost: someone on an Intel Mac gets no wheel, and bringing it back takes a new decision.

#### Dialog answered 2026-12-16 00:29 UTC

**Seven rules.** Ticket 41 left seven small Derived rules to this ticket because each affects which row or file goes, or how a loss is counted. They are: (1) when tables tie for most bytes in a full queue, the new row is refused; (2) a leftover that must be repaired first does not hold up other runs when the root is over its disk limit; (3) a failed delete is tried again at a later check, not at once; (4) a stuck delete's rows are counted where a finished delete's would be; (5) a keyed value replaced by a batch that was reported failed but did land may later be counted as delivered or lost; (6) a leftover file with no rows may be pushed, and a receiver must store and confirm it; (7) a file holding only rows of a failed batch does not close after 5 minutes. By your answer just now they are working defaults, but these touch losses and the receiver, so the build could not change them without you. Must it be decided now? No: each works as written and can change before a release. Do you want to confirm them?

- Answer: "Confirm all seven (Recommended)"
- The option's description: Text: the seven lose their "Derived" marker, and the record names them as confirmed. Each follows an answer you gave, and neither adviser found one wrong. Cost: changing one later means changing an answer of yours.
- What the question left out: ticket 41's seventh statement has a second half, that the size on disk is checked after each batch, stored or failed. It was not put, so it keeps its marker. The question also gave Astra's and Neon's doubts on 5, 6 and 7 only in the third option's description, "Discuss 5, 6 and 7", which was not chosen.

**Register.** What should happen to the two Product entries on the open-decisions register? They are "How the client reports its own failures to the host application" and "How the client behaves when the host application forks". The record answers both for the MVP. What stays open afterwards is on the specification's own list of open questions, except whether forked workers are ever supported, which is in ticket 08 only. Neon would remove both, Astra would narrow both.

- Answer: "Remove one, narrow one (Recommended)"
- The option's description: Text: the failures entry goes. The fork entry becomes: "Whether the client ever supports forked workers. For the MVP, decision 0013 refuses a production establish in a forked child." Nothing open is lost and nothing is listed twice. Cost: the two entries are treated differently.

#### Dialog answered 2026-12-16 00:44 UTC

**Host name.** How should the client find the host name? I checked prior art as you asked, through Astra and Neon, who read the sources. Rust observability projects read it in Rust through a small crate: OpenTelemetry Rust, Sentry Rust, Vector and dd-trace-rs use "hostname", and Temporal's core uses "gethostname". None calls rustix directly. Python clients (OpenTelemetry, Sentry, Logfire, ddtrace) use socket.gethostname. None states why it chose its crate, so this informs the choice and does not settle it. Both reviewers now advise a small crate in the core.

- Answer: "gethostname, in the core (Recommended)"
- The option's description: Text: "Expected dependency: the gethostname crate, for the host name, in the core." What Temporal's Rust core uses. Read in source: on macOS and Linux it calls rustix, which DuckDB's crate already brings in, so it should add one small crate. I change my earlier recommendation because nobody found calls rustix directly. Cost: one more crate to keep up to date.
- The prior art is below, under "Prior art on the host name".

#### Dialog answered 2026-12-16 02:25 UTC

Neon's first review found the gap this question closes.

**Done check.** How much of the MVP's done check may the build change without asking you? The five cases, their sizes and what each must show are your answers and cannot change. How each case is run and compared is Derived: for example, that each run's files are numbered from 1 with no gap, or that a refusal is tried both on a live run's file and on a leftover. By your answer "Working defaults", the build could drop such a step without asking, because none of the four limits you chose covers the check. Neon found this in review. It affects the text you are about to approve, so it is best settled now.

- Answer: "Ask before loosening (Recommended)"
- The option's description: Text: "The build may add to how the done check is run and compared. It drops or loosens nothing in it without the maintainer." The check is what tells you the MVP is done, so it should not get weaker unseen. Cost: a step that turns out not to work waits for you.

#### Approval, typed 2026-12-18 01:34 UTC (2026-12-17, US Pacific)

The approval did not come through the dialog, and it is recorded here as it happened.

- **The dialog.** The text was put for approval in four parts on 2026-12-16 at 02:46 UTC. The maintainer dismissed the dialog without answering, and asked for a visual report in place of the terminal text. The dialog was put again at 03:18 UTC with the report open. They dismissed it again, and asked for the report to be published as an artifact. Neither was an answer about the text.
- **What they were shown.** The report, published at 03:21 UTC as artifact version `1797391300-b8f8`, "Transect MVP: the plan in pictures". Its four parts are the dialog's four parts. It carries the whole text of decision 0013 and of the new `AGENTS.md`, with the SHA-256 of each. It marks two passages "New to you" and eleven "Not reviewed"; both are explained under "Review" below.
- **The message.** On 2026-12-18 at 01:34 UTC the maintainer typed a message that opens:

  > Before doing making anymore changes commit our existing changes.
  >
  > Overall, the MVP plan that was presented to me in that artifact is approved and makes sense.
  > I would like to think through and discuss the exact implementation plan and order a little bit more.

  The rest of the message asks for the build to be planned. That is outside this ticket, and is recorded with that plan.
- **The approval** is the sentence: "Overall, the MVP plan that was presented to me in that artifact is approved and makes sense."
- **What it covers.** The sentence names the plan in the artifact and not the four parts. So the plan for the next steps, written the same day, said: "Approving this plan confirms that sentence as the recorded approval of all four parts (the record's three parts and the new `AGENTS.md` text). The dialog is not put again." The maintainer handed that plan over for implementation at 01:51 UTC. The four parts are:
  1. decision 0013 from "What the MVP is, and when it is done" to "Derived statements";
  2. from "How processes share the work" to "Python";
  3. from "The hand-over" to "What the build must check first";
  4. the new `AGENTS.md` text.
- **The text approved.** Decision 0013 with SHA-256 `a0c84c6208959d5928f6edc19bb9460c998ed4a630282b48c23a17778b3bb8eb`, and `AGENTS.md` with SHA-256 `fa261efeb1fcf3692b605dd495e70987b864536e35a7c58f87ba6073b32a360e`. Both hashes are the ones the report shows, and both files are committed with those hashes in `6b6f440`. Neither changed between the report and that commit.
- **What it does not do.** Nothing is pushed or merged. The record adopts nothing and authorises no code until it is on main.

### Prior art on the host name

The maintainer asked for it in the first "Host name" answer. Astra (`codex --search`) and Neon (`agy`, with `curl`) each read it on 2026-12-15 local time, from the same neutral brief. This session opened no web page. It checked two claims itself, in crate sources already on this machine: `gethostname` 1.1.0 calls `rustix::system::uname().nodename()` on Unix, and `rustix` 1.1.6 offers that call behind its `system` feature. Nothing was run.

| System | Where it reads the name | With what | Stated why |
| --- | --- | --- | --- |
| OpenTelemetry Rust, resource detectors 0.13.1 | Rust | `hostname` 0.4.2 | For leaving the `hostname` command: "Avoid PATH-based command lookup" ([PR 885](https://github.com/open-telemetry/opentelemetry-rust-contrib/pull/885)). It had first refused a crate as a supply chain risk. None for this crate |
| Sentry Rust | Rust | `hostname` 0.4 | None found |
| Vector | Rust | `hostname` 0.4 | None found |
| dd-trace-rs | Rust | `hostname` 0.4.2 | None found (Astra only) |
| libdatadog | Rust | `sys-info` 0.9 | None found |
| Temporal's Rust core | Rust | `gethostname` 1.x | None found |
| OpenTelemetry Python, Sentry Python, Logfire | Python | `socket.gethostname()` | None found for the layer |
| ddtrace | Python, passed to its Rust part | `socket.gethostname()` | None found |
| OpenTelemetry Go | Go | `os.Hostname` | None found |

- **Fit.** No author states a reason for the crate or the layer, so by "Citing a comparable" this informs the choice and justifies nothing. The choice rests on decision 0003 and on the maintainer's answer.
- **Where the two disagree.** Astra read that Temporal's Python layer builds its identity with `socket.gethostname()`. Neon read that it makes no such call. Neither the question nor the record rests on it.

### What the answers settle

| Dialog | Answer | Where it went |
| --- | --- | --- |
| Derived | "Working defaults (Recommended)" | Decision 0013, "Derived statements"; `AGENTS.md`; the handbook's table of markers; the specification's Status header |
| Names | "One proposal, you approve (Recommended)" | Decision 0013, "Names"; `AGENTS.md` |
| Host name | Asked for prior art, then "gethostname, in the core (Recommended)" | Decision 0013, the table of dependencies |
| Platforms | "Drop Intel, musl waits (Recommended)" | Decision 0013, "Platforms"; decision 0007 |
| Seven rules | "Confirm all seven (Recommended)" | Comments only in the specification: the markers are gone from `refused_when_full`, `RefuseRowWhenQueueFull`, `is_first_leftover_in_line`, `is_passed_over_by`, `DiskLimits`, `CountStuckDelete`, `lost_after_store`, `swept_rows_lost`, `is_displaced`, `LoseRowToStoreFailure`, `WholeFilePush`, `CloseOpenFile` and `FileClosing`, for those statements alone |
| Register | "Remove one, narrow one (Recommended)" | `docs/project/open-decisions.md` |
| Done check | "Ask before loosening (Recommended)" | Decision 0013, "What the MVP is, and when it is done" and "Derived statements"; `CONTEXT.md`, "What ticket 42 decided" |

### The trace map, summarised

The map lists each statement of the record with its source. The whole of it was given to both reviewers, and its gaps are the questions above.

| Part of the record | Rests on |
| --- | --- |
| What the MVP is, and the five cases | `CONTEXT.md`, the answers of 2026-12-07; ticket 40, "Done check", "Lost rows" and "Test capture"; how each case is checked is Derived in tickets 40 and 43 |
| What is adopted, by name | Ticket 41's table of every recorded answer, rule by rule. A script placed each rule and surface of the specification in exactly one list |
| Open questions | Ticket 38, "Accept nine", "Snapshots" and "13 and 31"; the notes on questions 37 and 38 |
| Derived statements, names, host name, platforms after the MVP, register | This ticket's dialogs |
| Process model and limits | Tickets 38, 39 and 40 |
| The store, how it is linked and why | Ticket 39, "Engine" and its notes; costs from research 34 |
| Python rows and values | Ticket 38, and ticket 41 for wrong calls, closed handles and finer times |
| Hand-over, producer and receivers | Tickets 40, 43 and 45, and ticket 41's "Repeat check" |
| Failures and forks | Tickets 11, 14, 17, 26, 38, 39 and 40 |
| Crates and dependencies | Decisions 0003 and 0005; "For ticket 42" in tickets 39, 40, 43 and 45 |
| Left to the build, and what it must check | Ticket 41's "Points to know"; "For ticket 42" in tickets 40 and 45 |

### Review

One key moment, before approval, with the ticket's four questions. The lens for each tool is the ticket's own.

- **Conformance:** Codex with Astra (`gpt-6-astra`, high effort, `--search`, read-only).
- **Breakage:** `agy` with Neon (`gemini-4-neon-high`), in default mode and fenced: a copy outside the worktree, writes to `/Users/**` denied, and an allow list of `curl` and reading commands. An `agy` run records no model, so the flag and the conversation id are the evidence.
- **Checks on the reviewers:** each worked on its own copy. The copies' hashes matched before and after every run, and the worktree was unchanged.
- **Triage:** separate Claude Opus 5.5 subagents, neither author nor reviewer. One had Astra 1 to 5 and Neon 1 to 5, the other Neon 6 to 11 and two suggestions in Neon's fourth answer.

| Run | Codex session | `agy` conversation |
| --- | --- | --- |
| Advice on the unanswered points | 01a27c2d-d151-7552-8ea1-1c3e0e015efa | b80e2710-1447-4821-947d-9be6f11d6769 |
| Prior art on the host name | 01a27c3b-39a7-7bc1-ab6f-d67c82b116e1 | de406a76-3488-4f22-8aef-6233db92ba2d |
| Review, round 1 | 01a27c4e-e1fc-76d1-a972-1c6be1c110d0 | ce57a00a-0e36-45f5-997e-c1d070baf160 |
| Review, round 2 | 01a27cab-c055-71a3-a359-30a4b52b2092 | 6c79957f-b8c0-4fcd-806d-f52f4aa04061 |

**Round 1.** A is Astra's finding, N Neon's.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| A1 | The record said that writes raise only through a closed handle, but Python still raises for an unknown keyword | Valid | Both passages name it |
| A2, N2 | The `review-change` skill forbade code for any open question, adopted behaviour included; `plan-change` named only the register | Valid; invalid that `plan-change` would stop the fork refusal, which needs no answer | Both skills changed |
| A3, N9a | That a claim belongs to a run, and the 500 for any other broken layout rule, were stated without "Derived" | Valid | Marked |
| A4 | A sweeping run's final push is a default, not fixed | Valid | "by default", and the opt-out marked Derived |
| A5, N7a | `release.md` called the six targets decision 0007's | Valid | Reworded |
| N1 | The record said all seven statements were confirmed whole, and `CloseOpenFile` lost a marker the answer does not cover | Valid | The record names the half that stays Derived, and the marker is back |
| N3 | The limits table made one push at a time look like a setting, and the disk limits' settings look answered | Valid | Ticket 41's "One push" stated on its own; the disk limits' settings marked Derived |
| N4 | The build could have loosened the done check without asking | Valid, and the maintainer's to answer | Asked: "Done check" |
| N5 | Question 27's "Until decided" sentence is about Rust | Valid | The row says what it means for the MVP |
| N6 | pyright is not one of the repository's tools, and a proposal in `_transectpy.pyi` would fail `just py-stubtest` | Valid; the second half in part | The record says that pyright is added first, and keeps the proposal out of that file |
| N7b, N7c | Decision 0012 compared its targets with decision 0007's; `review-docs` named only the register | Valid | Both reworded |
| N8 | "Caret range" is wrong for a Python package | Valid | "range or pin", as decision 0005 has it |
| N9b, N9c | The producer record of the test receiver and layout version 1 were stated without "Derived" | Valid | Marked |
| N10 | Three figures from ticket 34 were right but mislabelled | Valid | Each says what was measured. The triager also named the machine for the two build times |
| N11 | What `write()` with no argument does is part of the API | Valid | Moved into the API proposal the maintainer approves |
| N12 | The register's arithmetic-overflow entry blocks planning | Invalid: it comes due with the first real arithmetic, and a plan can place the question before that step | None. Listed below |
| N13 | How pyright is supplied blocks planning | Invalid: decision 0008 says how a tool is added | None |

**Round 2.** Both read what had changed since round 1, and the whole text again. Astra found nothing. N is Neon's finding. T is an omission the triager found while checking Neon's second finding against the hand-backs, so no reviewer raised it. One Claude Opus 5.5 subagent triaged.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| Astra | No finding: "No confirmed high or medium findings" | None to judge | None |
| N1 | The record adopted hand-back passages that a later ticket had replaced: that a file with no rows is never pushed, that each leftover is opened before its push, and when a refusal is logged | Valid, medium. One claim corrected: no passage tells a receiver to answer 500 to an empty file | A reading rule: the specification wins over a hand-back, and between two hand-backs the later one wins. The hand-over names what ticket 41 changed. Any receiver may be sent a file with no data rows, and stores and confirms it |
| N2 | The record left out ticket 45's Derived rule that DuckDB's automatic loading and installing of extensions is turned off | Valid, medium | Added to "The local store", marked Derived |
| T2a | Half of one build check was missing: the same values in the Python package, and years that Python's `datetime` cannot hold | Valid, low | Added to "What the build must check first" |
| T2b | The four things ticket 41 says the Python documentation must say were missing | Valid, low | Added under "Python" |
| T2c | Two points left to the build were missing: how a subprocess is kept from holding its parent's lock, and what a failed early opening does | Valid, low | Added to "Left to the build", in two edits |
| T2d | What nobody has measured was missing: storing large rows, and DuckDB with a push loop in each task | Valid, low | Added to the costs |

**Eleven edits no reviewer read.** The brief allowed two rounds, so nothing after round 2 was reviewed. Measured: the copy Neon read in round 2 differs from the committed text in eleven places, all in decision 0013, and the other twenty files are the same byte for byte.

- Nine are the triager's edits for the table above: three for N1, one for N2, one each for T2a, T2b and T2d, and two for T2c.
- Two are the author's own, made just after: "The MVP ships for" became "The MVP runs on", and "How the client reports its own failures" gained the sentence that a leftover file that cannot be opened counts as one file (ticket 39, "Damaged file").
- By approval part: one in part 1 (the reading rule), two in part 2 (extensions, and what the documentation must say), seven in part 3, and one in the costs.
- The report marked each of the eleven "Not reviewed", and the approval names the plan as that report presented it.

**Two passages first shown in the report.** No dialog put either in these words, and the report marked both "New to you":

- the reading rule of N1. It rests on `CONTEXT.md` and on the hand-backs of tickets 40 and 45, which use the same rule between themselves, and changes no answer;
- the list under "Left to the build", which comes from ticket 41's "Points to know".

Both now rest on the approval itself.

### How it ran

- **Agent and capacity.** The ticket recommends Claude Code with Opus 5.5 at high effort. One session of Opus 5.5 (`claude-opus-5-5`) worked it on 2026-12-16 UTC, from the reading to the report and its publication, watched by an orchestrating session. On 2026-12-18 UTC the maintainer moved the same session to Fable 5.2 (`claude-fable-5-2`). Fable 5.2 recorded the approval and wrote this hand-back from the first session's drafts, checking each figure in it against the review files.
- **Reading.** Four read-only extractions ran on scratch copies, to save Claude capacity as the brief asked. Astra listed the specification's declarations and the answers of tickets 40, 43 and 45. Sol (`gpt-6.2-sol`) listed the answers of tickets 38 and 39. Neon listed every tracked passage that said nothing was adopted. A script then placed each rule and surface of the specification in exactly one of the record's lists: 97 of 98 rules and all 10 surfaces are adopted.
- **Dialogs.** Four dialogs put eight questions on 2026-12-16 UTC. The brief asked for a `preview` on each option. The tool refused the first call that carried one, so each description opens with the text the option leaves. "Host name" was answered with a request for prior art and put again with what was found.
- **The approval** came as a typed message and not through the dialog, as "Approval" above records.
- **The report.** At the maintainer's request the approval text was rebuilt as an interactive page, under `ai_tmp/`, from the two files as they stood. It adds nothing the record does not say. The orchestrator had said not to publish it. The maintainer then asked: "Publish that html page as a claude code artifact." It was published private to its owner. On 2026-12-18 the artifact server reports it as public. No session here changed that, and none can: the server gives a session no way to change who sees a page.
- **A note outside the repository.** The first session added a note to the maintainer's memory folder, "Long texts are shown as a visual report", with its line in the index. It records the request above.
- **The network.** `just initialize` and `just install-allium` ran as authorised. Neither session read a web page. The reviewers could, read-only: Astra through `codex --search`, and Neon with `curl` allowed. The one upload was the report. Nothing was pushed, posted or filed.
- **Commits.** Two, both local. The maintainer asked for the existing changes to be committed before anything else: `6b6f440` holds the 21 files as approved, with the Status line as it was. The second holds this hand-back.

### Points to know

**Files changed beyond the ticket's list.** The ticket names `AGENTS.md`, the register, the decision index, the manifest, the specification's Status header, three handbook pages, the repository map and decision 0007. Eight more files changed, each because it said that nothing is adopted or named something the record changed:

- `.agents/skills/plan-change/SKILL.md`, `.agents/skills/review-change/SKILL.md` and `.agents/skills/review-docs/SKILL.md`: review round 1 found that they forbade code for any open question, adopted behaviour included, or named only the register (A2, N2, N7c);
- `README.md`, `docs/README.md` and `CHANGELOG.md`: each said that nothing of the specification is adopted;
- `docs/how-to/release.md` and `docs/decisions/0012-project-managed-allium-cli.md`: each named decision 0007's six targets (A5, N7a, N7b).

Also beyond the ticket's list: in the specification, the "Derived" marker is gone from the seven confirmed statements, in comments only. And `.scratch/client-spec/CONTEXT.md` gained "What ticket 42 decided", as tickets 38 to 41, 43 and 45 each added theirs.

**Open points**

- **Merge.** The record is approved and not on main. Pushing, opening a pull request and merging each need the maintainer's own authorisation. Product code stays blocked until the merge.
- **Arithmetic overflow.** The register's entry comes due with the first real arithmetic in the MVP's code (N12). A build plan has to place that question before that step.
- **DuckDB's licences.** Nobody has checked the licences of the crates the `duckdb` crate brings in against `deny.toml`. The record lists it under its costs.
- **Six targets elsewhere.** `deny.toml` and `.github/workflows/release-pypi.yml` still name the six old targets. They were left to the change that adds DuckDB, on purpose.
- **The seventh rule's second half** stays Derived: that the size on disk is checked after each batch, stored or failed.
- **Temporal's Python layer.** Astra and Neon read it differently, as "Prior art on the host name" says. Nothing rests on it.
- **Dialog previews.** The dialog tool this session was given shows no previews, so no dialog here carried one.
- **Unread edits.** The eleven edits under "Review" were shown to the maintainer, marked, and read by no reviewer.

### Gates

- Baseline: `just check` on the untouched worktree at `9b45d4d` ended "All checks passed and the worktree is unchanged."
- Before the first commit, with the 21 files as approved: `just check` ended "All checks passed and the worktree is unchanged." That run includes `just check-docs`, `just check-agents`, `just check-specs` and `just analyse-specs`.
- With this hand-back in place and before the second commit: `just check` ended "All checks passed and the worktree is unchanged."
- `just initialize` and `just install-allium` succeeded before the baseline, as authorised. A fresh worktree needs both.
- A pass does not prove meaning: the checker is lenient. The record's lists of rules were checked by a script against the specification, not by the gate.
- No code was added. `ai_tmp/`, which holds the reviews, the triage, the report and the working files, is ignored and not committed.
