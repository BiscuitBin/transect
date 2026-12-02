# 23: Research the why: a declaration refused during a run

**Status:** handed back on 2026-12-01: findings, the answer on start-up and later, and one verdict ("It rests on no stated why") in the research file; nothing recommended; not pushed

**Blocked by:** None (can start immediately).

**External precondition:** Web research must be authorised in the session that picks this up.

**What to build:** The maintainer can see why comparable libraries fail loudly, or quietly, when a definition is refused after the program has started, and whether those reasons hold for this client, for a table declared while a run is in force. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20. Ticket 15 had put this question: "The specification gives the reason declaring may fail loudly as "it runs at start-up, where the developer can see it". Should that reason cover a table declared during a run, or should ticket 16 take up that case with the rest of the failure posture?" The answer was "Hand it to ticket 16". Ticket 16 ran in parallel from the same base and never gained the case. Asked in ticket 20 what should become of it, the maintainer chose "Follow-up ticket". The option read: "A research ticket, written on this branch, takes the case up as ticket 16 would have. The specification does not change."

What the specification proposes today. Check each against `docs/specs/transect-client.allium` before relying on it:

- **Declare at any time.** A table may be declared at any time, with or without a run in force (`DeclareTable`), and one declared while a run is in force is usable at once (`OpenCountersForLateTable`).
- **A refusal is loud.** A declaration that omits the tenant scope, or repeats a namespace and name with any difference, fails loudly and changes nothing: an exception in Python, an error result in Rust, never a panic (`LoudFailure` on `surface Declaring`).
- **The reason given.** "Declaring fails loudly because it runs at start-up, where the developer can see it" (the `@guidance` of `surface Declaring`). It does not cover a declaration made while a run is in force.

What to investigate:

- **A late refusal.** Why comparables that allow a definition after start-up fail loudly, quietly or not at all when it conflicts, and what their users reported.
- **Start-up and later.** Whether any comparable states a reason that distinguishes a refusal at start-up from one later in the program's life.
- **What loud costs late.** Whether a loud failure after start-up has been reported to end or harm a host, and what was done about it.

Where to start:

- `research/15-table-definitions-over-time.md`, "Declare at any time, usable at once", and "A tension in the specification's own guidance": OpenTelemetry's reversal in 2022, which jack-berg gave as a crash at run time "days" after start (otel-25).
- `research/16-client-shape-and-failure-posture.md`, Fit E: `client_golang`'s stated reason for checking at registration, that an inconsistency "will usually be detected at start-up time" (E7), with the file's note that a table may be declared later, where the start-up reason does not hold; and Micrometer's reasons for quiet set-up (E5).

Related open questions, by number and gist. Do not resolve them:

- 20: what makes a declaration valid, which ticket 21 researches.

**Research file:** `research/23-a-declaration-refused-during-a-run.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files lists it. Follow "Citing a comparable" in `CONTEXT.md`.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the library's own authors?
2. Does each fit argument face the differences: here a refused declaration is an error result or an exception, never a panic, and the host decides what to do with it?
3. Does the file recommend or imply a failure posture for a late declaration?

- [x] Each comparable records every field under "Citing a comparable" in `CONTEXT.md`, with at least one that chose otherwise
- [x] The file says whether any stated reason distinguishes a refusal at start-up from one later, and gives one verdict on the loud refusal of a declaration made while a run is in force
- [x] The file recommends no posture, and the specification is not edited
- [x] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No tracked file other than this ticket and its research file is changed, and no code is added

## Hand-back

The work is in `research/23-a-declaration-refused-during-a-run.md`, beside the issues folder. This section summarises it. It recommends no failure posture, the specification is not edited, no open question is answered, and no code is added.

### The maintainer's answers

Recorded verbatim, each under the question that was put. The first two were given on 2026-12-01 while the plan was made, the last two during the work.

**Web research and the baseline's recipes.** "Ticket 23's external precondition: is web research authorised for this ticket? Scope would be read-only fetching by me, my survey subagents, the Codex reviewers and the triage subagents; nothing posted, filed or sent. The research file header will record who authorised it and today's date (2026-12-01). Separately, may I run `just sync` / `just install-allium` if the baseline `just check` needs them on this fresh worktree?"

> Web + sync/install

**The reviewers.** "Which reviewer should run ticket 23's adversarial reviews (two key moments, sources and reasoning lenses, up to two rounds each)? Codex 0.172.0 is installed. I'm running on Claude Opus 5.5, so REVIEW.md prefers Codex."

> Request one review from Astra, Then request the other from Google's `agy` Neon.

The agent read this as the first key moment on Codex with `gpt-6-astra` and the second on Antigravity's `agy` with Gemini 4 Neon (High), each with both lenses, and said so in the plan the maintainer approved.

**The second key moment on `agy`.** "Key moment 2 is to run on agy (Gemini 4 Neon High). A test on section A2 found agy can fetch sources only with curl, and GitHub's unauthenticated API allows 60 calls an hour from this machine: it checked 3 of 8 quotations before being refused. The file cites ~80 GitHub threads. agy cannot be given a token (no credentials). How should key moment 2 run?"

> Sources on Codex, reasoning on agy

The option read: "Key moment 2's sources lens runs on Codex gpt-6-astra (which opened links without a limit at key moment 1) and only the reasoning lens, which opens few links, runs on agy."

**The verdict's category.** First put as a choice between the second and the third verdict, which the maintainer asked to clarify: "I'm not sure I follow at the moment. Do we need to answer this now, or can we leave it as an open question? Consider asking Neon (`agy`) or Astra (`codex`) for advice and see if that helps provide more clarity." Both were asked, read-only, with a neutral prompt. Both found that research 16's rule does not settle the case, both leaned to the third, and both found that the choice changes nothing else in the file and implies no posture; Astra judged that leaving it open would leave the "one verdict" box unmet, Neon that it would narrowly meet it. Put again: "Which label should research 23's one verdict carry? (Both advisers say it changes nothing of substance and implies no posture; Astra says leaving it open fails the ticket's "one verdict" box, Neon says it narrowly passes.)"

> No stated why (Recommended)

The option read: "Third verdict for the whole. The conflict cause is still reported as resting on client_golang's reason, which does not transfer to the late case; the omitted tenant scope rests on none. Both advisers lean this way."

### Findings

The research file surveys fourteen comparables: nine that refuse a conflicting definition loudly after start-up (A1 to A9: the Prometheus clients for Go, Python, Java and Rust, the Go standard library, grpc-go, Django, SQLAlchemy and OpenTelemetry Java's global), and five that went or stayed quiet (B1 to B5: the OpenTelemetry specification, OpenTelemetry JavaScript, Micrometer, .NET and Rust `metrics`). Each records what it does at a pinned version, read on 2026-12-02 (UTC); its stated why, quoted with its speaker and role; what is Inferred; where no stated rationale was found and where was looked; its constraints; its costs and dissent; its user reports, sorted by identical or differing, who registered, the form of loud and the harm; and its fit. 197 blockquotes from 144 links were checked by machine against sources fetched again into an empty cache: 191 matched character for character, 6 once whitespace was collapsed, none missing.

The ticket's three questions:

- **A late refusal.** Most of the loud comparables refuse a conflict whenever it is made, with a returned error (`client_golang`'s `Register`, the Rust `prometheus` crate), a catchable exception (`client_python`, `client_java`, Micrometer's core registry, Django, SQLAlchemy) or a panic (`MustRegister`, `promauto`, `ServeMux`, `flag`); grpc-go instead refuses any registration after `Serve`, with `Fatalf`. Their stated reasons: a binary should never expose inconsistent metrics, a failure at registration is easier to fix than a failed scrape, picking a winner hides a fault. The quiet ones' stated reasons: an error at instrument creation would crash an application that creates instruments throughout its life (an example, with no incident found behind it), libraries cannot coordinate, and losing telemetry is better than changing the application. Neither side's reasons transfer whole (fit). Of the user reports that repeat an identical definition, 6 of 18 are reloads, redeploys or tests and the rest repeat it inside one running program; of those with a differing definition, 8 name the application as registrant and 8 a library or framework.
- **Start-up and later.** Yes, in one project's own text: Effective Go names initialisation as a possible counterexample to its reason against a panic, for a library that cannot set itself up. OpenTelemetry's error-handling principles draw the same line; in their history a member gave a reason to fail at initialisation, and the only reason found that separates start-up from later is a participant's reading, and the specification's text does not apply it to instruments, though participants did, in discussion. Neither text is about a conflicting or invalid definition. `client_golang`'s reason, the one the specification's guidance echoes, contrasts registration with scrape and assumes registration at start-up. Mapping "start-up" onto "a run in force" is the author's step, labelled.
- **What loud costs late.** No report was found of a catchable exception or a returned error, refused after start-up, that ended a host. The processes reported to end other than plainly at start-up did so through a Go runtime fatal error where no refusal existed (grpc-go #1370, after `Serve`, during containerd's own initialisation), and through the panic of an unwrapped error or a Go panic, whose timing is not stated (greptimedb#2861; the Go plugin reports). jack-berg's "running fine for days" is an example; nine searches found no incident behind it.

**The verdict**, on a declaration refused while a run is in force: **It rests on no stated why.** The specification's reason, "it runs at start-up, where the developer can see it", is `client_golang`'s stated why for a conflicting redeclaration, and does not hold by its own terms for a declaration made while a run is in force that is not part of the host's own start-up (which one may still be); an omitted tenant scope rests on no comparable's stated why. Research 16's rule does not settle a reason that covers one cause only; the maintainer chose the third verdict (answers, above). "Never a panic" rests on the repository's lint policy. No comparable justifies either posture: every fit is "informs".

**What the findings bear on**: the `@guidance` of `surface Declaring`, `LoudFailure`, `RedeclarationReturnsTheSameTable`, open question 20 (each cause of refusal it adds is another way a declaration made while a run is in force can be refused), and who declares tables, which nothing records. The section reports and proposes no wording.

### Adversarial review

- **Key moment 1**, after the findings were drafted and before fit was written: Codex (codex-cli 0.172.0) with `gpt-6-astra`, at its default reasoning effort, `medium`, in a read-only sandbox with live web search (`--search`), one reviewer per lens, two rounds (`a506870`, `ffdbaeb`). Each session header names the model. In the first round the sources reviewer met GitHub's unauthenticated rate limit and continued through Codex's connected GitHub tool.
- **Key moment 2**, before hand-back, as the maintainer chose (answers, above): the sources lens on Codex as above; the reasoning lens on Antigravity's `agy` 1.5.21 with Gemini 4 Neon (High), `--model gemini-4-neon-high --mode plan --sandbox`, with a session-only `--settings '{"permissions":{"allow":["command(curl)"]}}'` and the prompt attached to `-p=`. Without that allow rule plan mode refused the shell, and `agy` has no other way to open a URL. The first round's output names the model; the second's says the identifier was not exposed, so the `--model` flag is the evidence. Two rounds (`e80a0ac`, `a646125`). GitHub's unauthenticated API was exhausted for much of this key moment, so both reviewers read some threads as github.com HTML pages; comments collapsed there were checked by the triagers against the REST API instead.
- **Preflights.** Before the survey, a Codex session confirmed `gpt-6-astra` in its header and opened a pinned raw file and an issue comment; it quotes at most 25 words of a source, so its prompts asked it to report matches and differing spans. `agy` quoted both sources verbatim with the allow rule above. A test of one section (A2) found the rate limit, which led to the maintainer's choice for key moment 2.
- **Triage.** Every finding was triaged by a fresh Claude Code subagent on Claude Opus 5.5 (`claude-opus-5-5`), neither author nor reviewer: one per lens in each first round, one for both lenses in each second round. The triagers fetched every source they relied on through `gh api` or `raw.githubusercontent.com`, read-only. One tried to install SQLAlchemy in a scratch environment to run it; the permission system refused, so those findings rest on SQLAlchemy's source and tests. The author applied each triage's text, checked that each old text occurred once, and re-ran the quotation check after every round.
- **The verdict's category** was put to the maintainer, who asked for advice from Astra (Codex, `gpt-6-astra`) and Neon (`agy`, Gemini 4 Neon (High)). Both were asked read-only with a neutral prompt; their answers are under `ai_tmp/client-spec-review/23/verdict-advice/`.
- **Before key moment 2**, the author's advisor, a reviewer model that sees the whole session, read the plan for the fit and the verdict. On its advice the evidence on invalid definitions that the draft had left out (B1.39, A5.12 to A5.14) was restored, both sides were held to one standard, and L1 was narrowed to say an edited reload is refused here.
- **Coverage.** Codex's sources tables report links opened in every section from A1 to B5 in all four rounds: 143, 154, 161 and 173 links, counted by comment anchor, so more than the file's 144 distinct links. In the first round every link was opened but one, an obsolete `master` link inside a quotation. At key moment 2 it fell back to github.com HTML pages after the unauthenticated limit (98 refusals in round 2), and in round 1 could not open ten quotations in collapsed review comments; the triager checked those ten against the REST API, and all matched. A5.20, A5.21 and B1.50, added in the last round, were checked only by their triager and the author's script. The reasoning reviewers opened what they tested, from one to five links per section.
- **Files.** Prompts, findings and triage are under `ai_tmp/client-spec-review/23/`, the survey under `ai_tmp/23-survey/` and `ai_tmp/23-sources/`; none is committed.

**Every finding, 39 in all, and the suspicions.** Moment 1 is "1", round 1 "1"; S is the sources lens, R the reasoning lens. Suspicions are listed by the number the triage gave them.

| Moment, round, lens | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1, 1, S | 1 | Micrometer's Prometheus registry still throws on a type clash under the same name and tags | Valid | B3, A1 and the summaries say so; B3.21 to B3.24, including the registry's own test |
| 1, 1, S | 2 | .NET also checks the measurement type at creation | Valid | B4 says so; B4.6, B4.7 |
| 1, 1, S | S1 to S4 | No missed rationale; `client_python` #745 and HikariCP #848 as harm; a dead `master` link in B1.16; no role misattributed | No claim, or invalid as a defect | #745 added to A2 as a refusal after start-up, caught; no other edit |
| 1, 1, R | 1 | Micrometer #2399 merged four reports into one "after start-up" row | Valid | Split into four rows, each with its own time; B3.25 to B3.30 |
| 1, 1, R | 2 | grpc-go #1370 called plainly "after start-up" | Valid | "After `Serve`, during containerd's own initialisation"; A6.7 |
| 1, 1, R | 3 | `GlobalOpenTelemetry` called a start-up line | Valid | An order of calls, early use recommended |
| 1, 1, R | 4 | Django's reload taken as always late | Valid | Identity by class name and module, not time |
| 1, 1, R | 5 | OpenTelemetry's principle narrowed to configuration | Valid in part | Stated for the API and SDK, with configuration as examples |
| 1, 1, R | 6 | Effective Go called "the one text" | Valid | Uniqueness claim dropped |
| 1, 1, R | S1 to S4 | `client_golang` #733's error; Java #2561's handler; coverage; no posture | Valid in part, or no claim | #733 is the error for an equal collector; #2561 "logged", caught or rethrown not shown; B1.37 |
| 1, 2, S | 1 | SQLAlchemy refuses only repeated positional items | Valid | A8 rewritten; A8.3, A8.4 |
| 1, 2, S | 2 | SQLAlchemy keeps both duplicate classes | Valid | A8 rewritten; A8.5 to A8.7 |
| 1, 2, S | 3 | B1.30 cited for B1.29 | Valid | Label corrected |
| 1, 2, S | S4 to S6 | `client_python` #537; searches bounded; pins | Valid, or checked | #537 added to A2 (A2.9, A2.10); every pin confirmed newest |
| 1, 2, R | 1 | Go plugin reports called "after start-up" | Valid | "When the plugins were loaded, not stated" |
| 1, 2, R | 2 | Micrometer #8141 "asked for it loud" | Valid | Three alternatives, for diagnosis; B3.31, B3.32 |
| 1, 2, R | 3 | #8141's registrant called framework instrumentation | Valid in part | The family's registrant only; B3.33 to B3.36 |
| 1, 2, R | 4 | "Applies it to no instrument" | Valid | Where `sdk.md` does and does not cite the principle; B1.38 |
| 1, 2, R | R5 to R8 | Three threads unopened; "most reports" untallied; no counter-example; no posture | Checked, valid, or caveat | All 19 quotations confirmed; both "most" claims replaced by counts |
| 2, 1, R | 1 | B1.20 called the authors' reason; B1.13 left out of the headline | Valid in part | B1.20 called a participant's (a `CONTRIBUTOR`'s) reading everywhere; B1.13 its own bullet |
| 2, 1, R | 2 | The verdict's constraints, its category and L4 | Valid in part | Labels corrected; A1.18; the category put to the maintainer, who chose the third |
| 2, 1, R | 3 | L8 unused; rows not facing L3 | Valid in part | Python and Rust split in six rows; A5.15, A5.16 |
| 2, 1, R | 4 | L7 used against the loud side only | Valid in part | L7 means "cannot be weighed" |
| 2, 1, R | 5 | A5.14 misdescribed | Valid in part | About a check at `Parse`; A5.17 to A5.19 |
| 2, 1, R | 6 | B2.4 set aside on L2, which it does not state | Valid | B2.6; constraint re-sourced |
| 2, 1, R | 7 | B3.10 and B3.12 misread | Valid | B3.10 about logging; B3.12 holds |
| 2, 1, R | 8 | A1.8 set aside on L2 | Valid | Set aside on L3 |
| 2, 1, R | 9 | Invalid-definition evidence listed incompletely | Valid | B1.40; the list made complete |
| 2, 1, R | 10 | L5 used as decided | Valid in part | Ranking removed; marked undecided |
| 2, 1, R | 11 | L6 omits the push-side cost | Valid in part | L6 names B1.15, B1.32 |
| 2, 1, R | 12 | "Rows above" names rows not above | Valid | Points to sections A and B; counts confirmed |
| 2, 1, R | S1 to S3 | Coverage; B1.16; #537 and #2561's effects | Out of scope, resolved, or invalid | No edit |
| 2, 1, S | 1 | reyang on #2270: registration is not initialisation | Valid | B1.41 to B1.44; in the synthesis as informs |
| 2, 1, S | 2 | jmacd on #153: no returned errors either | Valid | B1.45 to B1.49; in the synthesis as informs |
| 2, 1, S | S3, S4 | Ten quotations unopened; searches bounded | Invalid, or valid in part | All ten match their REST bodies; no edit |
| 2, 2, R | 1 | L7 applied to one side only | Valid in part | Applied to both: B1.29, B3.10, B1.40's defaults and B1.13's remedy marked not weighable |
| 2, 2, R | 2 | ianthehat's dissent and what Go shipped | Valid in part | A5.14 also rests on L2; the dissent ends with rsc's rule and ianthehat's reply |
| 2, 2, R | 3 | A5.15, A5.16 against this client's `Result` | Valid in part | L2 premise and two outcomes faced; `#[must_use]` sourced |
| 2, 2, R | 4 | A1.18 over-read; A1.13 called fitting | Valid | A1.7's reason separated from what `Register` checks; A1.13 Inferred |
| 2, 2, R | 5 | B1.43's premise and conclusion inverted | Valid | Conclusion "not part of initialisation"; premise under L2 |
| 2, 2, R | 6 | jmacd's own #2270 left out of the B1 fit | Valid in part | Added, with its withdrawal (B1.44) |
| 2, 2, R | 7 | Effective Go held to a looser standard | Valid in part | Credited with what it says |
| 2, 2, R | 8 | B4's throws, B3.23 in the verdict | Valid in part | B4 row gains them |
| 2, 2, R | 9, 10 | A5.19; B1.18 to B1.23, B1.31 unverified | Invalid | All match their REST bodies |
| 2, 2, S | 1 | bogdandrutu's reason to fail at initialisation missing | Valid | B1.50; "only reason found" narrowed in five places |
| 2, 2, S | 2 | The `flag` dissent stops early | Valid | A5.20, A5.21 |
| 2, 2, S | 3 to 5 | B1.18's URL; method; searches | Invalid, or out of scope | B1.18 matches its REST body; no edit |

### Open points

- **Not reviewed again.** The last round's 21 edits, B1's "No stated rationale found" added by the author after it, A5.22 and the fixes from the final code review were applied after the last adversarial round, as `REVIEW.md` allows two rounds at most. Each was checked by the quotation, label and field scripts and by `just check`, not by a reviewer.
- **Read, not run.** Micrometer's type check in its Prometheus registry rests on the registry's own test, and SQLAlchemy's two behaviours and .NET's measurement-type check on their source; no Java, .NET or SQLAlchemy was run. Each is marked in the file.
- **How the Python and Rust forms differ** (L3) is Inferred from the languages, apart from `#[must_use]`, which is sourced.
- **Not examined**: the OpenTelemetry Go, Python and .NET SDKs at their latest tags, grpc Python's late registration, Dropwizard Metrics, Go's `expvar`, and Hibernate and Entity Framework model building ("Candidates not examined").
- **Research 16's rule** did not settle a reason that covers one cause of a behaviour and not another. The maintainer settled it here, for this verdict; a later ticket may meet the same case.
- **The verdict would need taking again** if open question 20 adds causes of refusal.
- **Who declares tables**: many of the quiet side's reasons rest on third-party libraries declaring, and nothing records whether they will.

### Final code review

`code-review` at medium effort on `8e0b4d1..c5e6c86` raised two important findings and four nits, and the author's advisor raised the same two and three more on the hand-back's summary. All were applied:

- The B1 fit row and this hand-back said, unscoped, that the only reason found separating start-up from later is a participant's reading, against the file's own "Yes" on Effective Go. Scoped to OpenTelemetry's history in three places.
- This hand-back gave a time to process ends whose time is not stated, and dropped the Go plugin panics. Reworded from the research file.
- The hand-back's summary restated the asymmetry between loud and quiet reasons that the reviews removed, and said the reason fails for every declaration made while a run is in force rather than those not part of start-up (L4). Rewritten.
- Nits: "answers, below" pointed the wrong way; the table described B1.20 with a different word from the file; L5 had no verb and quoted `CONTEXT.md`'s wording as the maintainer's; nothing quoted showed `flag` letting the empty name through or panicking on a redefinition (now A5.22, with the empty name marked "read from source").

### Gates and files

- Baseline, on the untouched worktree at `8e0b4d1`: `just check` ended with `All checks passed and the worktree is unchanged.`
- With this hand-back in place, before its commit: `just check` ended with `All checks passed and the worktree is unchanged.`
- Against the branch point, `8e0b4d1`, the branch changes only the research file and this ticket. `main` has since moved on (ticket 24's merge, `acf7d84`), so a plain diff against `main` also shows ticket 24's files. Nothing was pushed and no pull request was opened.
