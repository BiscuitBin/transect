# 26: Decide the open questions tickets 21 to 24 researched

**Status:** ready-for-agent

**Blocked by:** tickets 21, 22, 23 and 24, whose findings are put. All four are handed back and merged.

**What to build:** The maintainer decides, or knowingly leaves open, what tickets 21 to 24 researched, and the specification carries what is decided. Those tickets handed back findings and recommended no answer. This ticket puts each question to the maintainer with what the research found, for and against, records the answers verbatim in its hand-back, and carries them into `docs/specs/transect-client.allium` with the `tend` skill. The specification stays a proposal: this ticket adds no code, no type, no dependency and no decision record, and it closes no open question the maintainer has not answered.

It reaches no web and cites no system beyond what the four research files and research 16's N1 record, so it has no external precondition.

Open questions are named by their number and gist at `75cd88a`, and every line number below is that commit's. Numbers and lines shift when a question is removed, so trust the gist. The research files give line numbers at `8e0b4d1`, before ticket 25 changed the specification: do not reuse them.

What the specification proposes today, set by set. Check each against the specification before relying on it:

- **Set a, what makes a declaration valid (ticket 21).**
  - 20, what makes a declaration valid (`:1504`). In its words: "What makes a declaration valid: which table, namespace and column names are allowed, which columns may form a keyed table's key and whether their order matters, and what happens to a column name that collides with a field the client adds? Until decided, the only declarations refused are one that omits the tenant scope and one that conflicts with an earlier declaration."
  - Two refusals only, both loud (`DeclareTable`, `:449`; `LoudFailure`, `:1155`). Names are compared as written (`DeclareTable`; `RedeclareIdenticalTable`, `:463`).
  - A keyed state table's key "is compared as written, order included, until open question 20 is decided" (the comment above `TableDefinition`, `:95`). Two rows share a slot when `same_key` says so (`shares_slot_with`, `:357`), and `same_key` is a black box (`:64`).
  - The hand-over carries the fields the client adds beside each row's values (`surface HandOver`, `:1307`). Its form is open question 15 (`:1500`), still open.
- **Set b, one namespace per table, and a default (ticket 21).**
  - 10 (`:1498`): "Does every table belong to exactly one namespace, and is there a default namespace? Until decided, every declaration names one, and a table is known by its namespace and name."
  - It leans on 9, what a namespace promises beyond a name (`:1497`), which no ticket researched and this ticket does not put.
- **Set c, a declaration refused during a run (ticket 23).** No open question owns it.
  - A table may be declared with or without a run in force (`DeclareTable`), and one declared during a run is usable at once (`OpenCountersForLateTable`, `:470`).
  - A refused declaration fails loudly, whenever it is made (`LoudFailure` on `surface Declaring`, `:1148`).
  - The reason the specification gives: "Declaring fails loudly because it runs at start-up, where the developer can see it" (the `@guidance` of `surface Declaring`, `:1170`).
- **Set d, one client handle from several threads or tasks (ticket 22).**
  - 27 (`:1511`): "May one client handle be used from several threads or tasks at once? Before deciding, search prior art, and weigh what users of the Rust client and users of the Python client would each expect. The research in .scratch/client-spec/research/16-client-shape-and-failure-posture.md informs this; it covers neither asyncio tasks nor that comparison. Until decided, a handle may be used from several threads or tasks at once."
  - `SharedHandle` (`:1256`) states the interim. `NeverFailsNeverBlocks` (`:1233`) and `DiscardWriteThroughClosedHandle` (`:606`) are what an answer touches.
- **Set e, names for core and confluence (ticket 24).**
  - 18 (`:1503`): "What is core renamed to, and is there a better name than confluence? Settled: establish is final, and core is renamed. Confluence is a well-known product, and core already names the libtransect crate here. Until decided, this module uses confluence and core."
  - The Vocabulary says the two names "are provisional, and establish is final" (`:58`).

What the research found, and where. Each file's last section reports and decides nothing, and its verdicts are findings, not decisions:

- **Sets a and b:** `research/21-what-makes-a-declaration-valid.md`, "Comparables that chose otherwise", "Fit" and "What the findings bear on in the specification". It treats open question 20 as four parts: names, keys, collisions with names the system adds, and when the check runs. Ticket 21's hand-back says of the fit: "No comparable justifies."
- **Set c:** `research/23-a-declaration-refused-during-a-run.md`, "This client's constraints" (L1 to L8), "Start-up and later", "The verdict" and "What the findings bear on in the specification". Its one verdict: "It rests on no stated why." The maintainer chose that label on 2026-12-01, and ticket 23's hand-back records the question.
- **Set d:** `research/22-a-client-handle-shared-between-threads-or-tasks.md`, "Weighing the findings, by candidate answer", "One behaviour for both clients" and "What the findings bear on". It weighs three candidates: a handle shared; one thread or task at a time; shared in one client and not in the other. It says: "Every fit verdict below is "informs"."
- **Set e:** `research/24-names-for-core-and-confluence.md`, "The kind test", "The names at a glance", "Comparables that fit the kind only in part" and "What the findings bear on". It gives no fit verdicts, since a name is not a behaviour. Its closing section "chooses no name, ranks none, and leaves open question 18 as open as it found it".

The work, in this order: set a, then b, c, d and e. Set c comes after set a because research 23 says its verdict "would need taking again if open question 20 adds causes".

**Set a, open question 20.** Put it as its four parts, in research 21's order. The question may be narrowed part by part, as ticket 20 narrowed open question 13.

- *Names.* Which table, namespace and column names are allowed, and whether case is folded. The research's own "Not known": what the collector or the final store accepts. Put beside them what research 21 found the specification does not say: "whether a declaration with two columns of one name is refused, though columns are known by their names".
- *Keys.* Which column types may form a key; whether a key column may be optional; whether order matters to whether two keys are the same. Put beside them what research 21 found the specification does not state: "Whether a key column must be declared, required or unrepeated, and whether a keyed state table's key may be empty, is not stated." It also found that how `same_key` treats NaN, -0, JSON text or an absent value is not defined. These are several questions; use as many dialogs as they need.
- *Collisions.* What happens to a column name that collides with a field the client adds. Research 21 found that whether those fields and the columns meet in one set of names depends on the hand-over's form: "Not known: the hand-over's form (open question 15 settles only that it is pushed); what the collector does with a row." Open question 15 is not put here. Say both in the question, and give "Leave it open" its usual place and no more weight than any other option.
- *When the check runs.* Put only if an answer above adds a cause of refusal. Today's two refusals are checked at declaration. Whether a refusal should be loud for a declaration made during a run is set c's, not this part's.

**Set b, open question 10.** One question, or two if a default namespace is put apart from "exactly one". Research 21 found stated reasons for having namespaces, and PostgreSQL's reason for a default found on a search path with the cost it names. Cite the maintainer's leaning as a leaning: "Currently, name only. Leave an open question to explore further along the proposed dimension as well as others." (`CONTEXT.md:84`). Say in the question that open question 9 is not researched and is not put.

**Set c, a declaration refused during a run.** Put after set a. If set a added a cause of refusal, say in the question that research 23's verdict covers only today's two causes.

- *The `@guidance` sentence and `LoudFailure`.* The verdict is that the loud refusal of a declaration made while a run is in force "rests on no stated why": the sentence's reason is `client_golang`'s for a conflicting redeclaration and does not hold by its own terms for a declaration that is not part of the host's start-up, and an omitted tenant scope rests on none. Put what becomes of the sentence, and whether `LoudFailure` keeps covering such a declaration. Research 23 says the verdict "does not say the behaviour is wrong, and it does not favour a quiet refusal", and that no report was found of a catchable exception or a returned error, refused after start-up, that ended a host. Give both sides.
- *No quiet refusal can be previewed.* Research 23's L7: "The specification defines only the loud refusal." Defining a quiet one is a design this ticket may not make. So no option's preview holds a quiet refusal the agent wrote: the options are to keep the loud refusal, with the sentence reworded or not, to record an open question, or to leave everything as it is. If the maintainer wants a quiet refusal, ask which parts of it they are deciding, and record it in a new `open question`: what they decide as "Settled" with a statement that the rules do not model it, what they do not decide as the question, and today's behaviour "Until decided". The agent defines no part of it. That framing is the ticket author's, not the research's: say so in the question.
- *The delegated posture.* `CONTEXT.md` records under "Where a choice was delegated" (`CONTEXT.md:87`) that the maintainer did not pick the failure posture, and research 23 points there. Say so in the question.
- *Who declares tables.* Research 23: "Whether third-party libraries will declare tables is not recorded anywhere in the specification or `CONTEXT.md`." Many of the quiet comparables' reasons rest on it. Put whether they will, with "Not known yet" as an answer, and where the answer is recorded. If recording it would decide the product's design, stop and ask, as "The register" below says.

**Set d, open question 27.** Three kinds of question, each in a later dialog than the one before.

- *Which candidate.* Shared, one thread or task at a time, or split between the clients, with "Leave it open". For each, give what research 22 reports under it for threads, async tasks, the carried tenant binding and a thread or task that outlives the block, and its cost. Among the costs: under sharing, how a handle's own state is kept safe bears on "never blocks", and a write on one thread can race a close on another, which the rules do not order; under one at a time, only Rust can enforce it with no run-time outcome, and a Python run-time refusal that raises would contradict `NeverFailsNeverBlocks` as written. Say that no primary source states what Rust or Python users in general expect, and that PyO3's rules for sharing a class between Python threads "were not surveyed".
- *Whether it is one behaviour.* Research 22 leaves it to the maintainer: "Whether either counts as one behaviour under the standing guidance is the maintainer's to say." Put it for the candidate chosen.
- *What the candidate leaves unsettled.* Of the split, research 22 says: "Either client could be the one that refuses." Of one at a time, it says "whether it may pass from one to another is not settled by the candidate", and that in Python "the refusal could be documentation alone, or a run-time check that, to keep the promise, could not raise". Put each of these the chosen candidate leaves unsettled, with "Leave it open". No preview fills one in: what the maintainer does not answer stays in open question 27 as a question.
- *The question's stale sentences.* Open question 27 still says "Before deciding, search prior art" and that research 16 "covers neither asyncio tasks nor that comparison". Research 22 has since done both. Every preview, the one for "Leave it open" included, shows the question's whole text as the option would leave it, and what becomes of those two sentences is the maintainer's choice, as the premise of open question 17 was in ticket 20's question 12.

**Set e, open question 18.** Core is to be renamed; confluence may be. Of confluence the maintainer wrote: "the name is accurate, and I like it, but I'm open to alternatives". Research 24 lists the names of 21 comparables for the core's kind and 17 for the confluence's, ranks none, and a dialog holds at most four options, none recommended. So the agent does not pick which names are shown. It forms a shortlist by the rule below, shows the maintainer the rule and what it removed before any name is put, and applies the maintainer's rule instead if they change it.

- *The rule.* Its three tests are from the plan the maintainer approved for this ticket, which is not tracked in this repository. Their wording in research 24's terms is the ticket author's, and so are five readings the plan did not state: a compound is split into section C's entries; test 1 is passed by a comparable, and so by every name in its row; for core, test 1 is read from the table's cells; test 3 keeps a name that only occurs in passing; and each question before the last takes any number of picks. When the rule is shown, say that the three tests are from that plan, which a reader of this repository cannot check, show each reading as the author's, and put whether each test and each reading stands. A name is one of the 36 entries of research 24's section C, C1 to C36, so a compound such as `MeterRegistry` is taken as the entries section C gives for it, each tested on its own.
  1. **Kind.** The name is used by a comparable that holds all three parts of research 24's kind test. For confluence, those are the comparables its bullet "Which hold all three parts of the kind test" names. For core, research 24 has no such bullet, so read each row of the table under "The component behind a facade (A)": a part does not hold where its cell says "Fails", "In part" or "Not shown", or says the part holds only through another object that is installed, which research 24 counts as holding only in part. A part holds where the cell says the component is replaceable, since the test's second part reads "or at least replaceable". The two shapes research 24 says "are not failures of the test" remove no name, and neither does the condition it puts on B5: the option's description states them. Where a cell fits none of these readings, the name stays and the description quotes the cell. The hand-back records how every cell was read. Research 24 says which object each part of the test holds for where "a comparable's installed object and its backend are different things". Where a name is of a part below what is installed, or is one word of a compound, the list shown with the rule marks it. Whether such a name passes is put to the maintainer when the rule is shown, before any name is put. These questions about the rule are about how names are shown, not about the specification, so "Leave it open" has no text to preview: its description says what follows. While one is unanswered, no name is put for the word it bears on: core alone for the reading of the table's cells, both words for the others. For a word with no name put, the maintainer may still name a word; otherwise open question 18 keeps what it says of core, the last question for confluence holds only the two ways of keeping it, and the hand-back says which question was left unanswered.
  2. **Reason.** Nothing is removed by this test. Each option's description says whether research 24 found a reason the authors gave for the word, with its speaker, or says "None found".
  3. **Clash.** The name is not one that research 24's "Other meanings" lists as already a term in this repository, before its sentence that begins "Others occur in passing". A name that only occurs in passing stays, and the description says where; for SDK, that is where the glossary says the client is not called "SDK" (`glossary.md:18`). A product, standard-library item, crate or PyPI project of the same name removes nothing: the description states it.
- *Confluence.* Put whether it is kept and final, kept and still open, or replaced by a name from its shortlist. What confluence already means elsewhere is in research 16's N1, which research 24 does not repeat: read it before drafting the question.
- *Core itself is not a candidate:* open question 18 settles that it is renamed. Research 24 reports `zapcore.Core` as prior art; say so if the maintainer asks.
- *More names than a dialog holds.* Put core's surviving names and confluence's apart, each in the order of research 24's table and each name once, at its first row, three to a question with "None of these" last, across as many questions as they need. Each question before the last takes any number of picks, if that reading stands; the last takes one. The last question holds at most three names for core and two for confluence. If more are picked than it holds, say how many it holds and put the picked names again in the same way until they fit. If a repeat removes no name, stop repeating: unless the maintainer names a word, no name goes into that word's last question, core is treated as if no name was picked for it, and the hand-back lists the names still standing. The last question for core holds the picked names and "Leave it open"; the last for confluence holds them beside the two ways of keeping it. If no name is picked for core and the maintainer names no word, no last question is put for core: open question 18 keeps what it says of core, and the hand-back says so. The last question for confluence is put even if no name is picked. The maintainer may name any other word at any point. A name may be on both shortlists. A pick before a last question changes nothing on the other shortlist. Whichever last question is put second, the description of a name the first one chose says so and quotes the glossary's sentence. If the maintainer chooses one word for both, put which of the two takes it as a question of its own; until that is answered neither rename is carried, and open question 18 keeps what it says. The glossary says of its terms: "These words mean one thing here." (`glossary.md:11`).
- *Record.* The hand-back lists every name research 24 gives, and for each one removed, the test that removed it.
- *A chosen name's reach.* Each preview for a name holds open question 18 and the Vocabulary sentence as they would read. A new name for core then replaces it in:
  - `Run.core` (`:230`), `CoreKind` (`:129`), `EstablishProductionCore` (`:501`), `EstablishFakeCore` (`:525`), `AcceptRowOnFakeCore` (`:726`), `FakeCoreRecordsWrite` (`:759`) and `FakeCoreRecords` (`:1471`);
  - the `core` parameter of `HostEstablishes` (`:502`, `:526`, `:1181`), and every rule, derived value, invariant and surface that reads `core` or `run.core`;
  - the text of open questions 18, 23, 34 and 35, which hold 17 uses of the word, and 23 uses in comment lines, counted at `75cd88a` by a search for the whole words "core" and "cores" with case ignored. Count again before relying on it;
  - `docs/project/glossary.md` (`glossary.md:24`, `glossary.md:38`, `glossary.md:39`).
- *A new name for confluence* has the same reach, and its preview holds the same two texts. It replaces the word in:
  - `entity Confluence` (`:171`), `CreateConfluence` (`:436`), `DeveloperCreatesConfluence` (`:437`, `:1152`), `ForkCopiesConfluence` (`:559`), `InheritedConfluenceCarriesState` (`:569`), `OneRunInForcePerConfluence` (`:1105`) and `InheritedConfluencesStayInert` (`:1123`);
  - the type of `origin` (`:175`), and the `confluence` field and its type in `Table` (`:201`), `ClientHandle` (`:215`) and `Run` (`:228`);
  - every rule, derived value, invariant and surface that reads `confluence`, `Confluence` or `Confluences` (`:1124`);
  - the text of open questions 18, 22, 23 and 24 (`:1503`, `:1506`, `:1507`, `:1508`), and comment lines. Count every use before the question is put, as for core;
  - `docs/project/glossary.md` (`glossary.md:25`, `glossary.md:37`, `glossary.md:38`).
- *Put, not edited:* `CONTEXT.md` says "production core" (`CONTEXT.md:223`) and uses confluence (`CONTEXT.md:29`, `CONTEXT.md:118`, `CONTEXT.md:222`), and `.scratch/prototype-confluence/` uses core and confluence throughout as a record of a sketch. What becomes of each is the maintainer's choice.

How each question is put, in every set:

- Read the research file's sections named above again before drafting a question.
- Put the questions with `AskUserQuestion`, at most four to a dialog. A question whose answer depends on another's goes in a later dialog. Each question stands on its own, with the finding it rests on in its text.
- Each option comes from what the research reports, or is "Leave it open", in the same place every time. No option is marked as recommended.
- Each question states the research's evidence for and against, and each option's description states its cost. Ticket 20's second review round found two questions that had left out evidence material to the choice, and both were put again.
- Each option's preview holds the exact text it would leave in the specification. The preview for "Leave it open" holds the text as it stays.
- An option's description says which comparables inform it. None justifies: see the rules.
- Record each answer in the hand-back, verbatim, under the question put, with the text of the preview chosen. Ticket 20's hand-back had to record: "The previews are not in the repository."
- Where the maintainer finds a decision unclear, say whether it must be decided now, ask Astra (Codex, `gpt-6-astra`) and Neon (`agy`, Gemini 4 Neon) for advice, read-only and with a neutral prompt, then put it again with what each said. Ticket 23 did this for its verdict's label.
- If the maintainer asks for more research instead of an answer, write the follow-up ticket on this branch, as ticket 20 did, and leave the question and its interim as they are.
- Carry each answer into the specification with the `tend` skill. Remove or narrow the open question, and state the decision where its rule or comment sits. Keep "Until decided" for what is left open. A decision the rules do not model yet is recorded as "Settled" in its open question with a statement that the rules do not model it, as open question 26 does. Mark anything the agent filled in "Derived".
- Run `just check-specs`, `just analyse-specs` and `just check-docs`, and commit the set.

Beside the sets:

- **Text that restates what is decided.** `docs/how-to/work-with-the-specs.md` says the module carries 30 open questions (`work-with-the-specs.md:46`), and `docs/project/glossary.md` marks confluence and core provisional (`glossary.md:37`, `glossary.md:39`): update them in the same change as the answer that makes them wrong. Removing a question also fixes every comment that cites it by number.
- **`CONTEXT.md`.** It restates some of what is put: one behaviour for Rust and Python (`CONTEXT.md:29`), the namespaces leaning (`CONTEXT.md:84`) and the delegated failure posture (`CONTEXT.md:87`). A ticket does not edit `CONTEXT.md`: put to the maintainer what becomes of each line an answer makes stale, and edit it only as they choose, in a commit of its own.
- **`REVIEW.md`.** Three places name the tickets it covers, and none names this one: the precondition on the maintainer's recorded answers (`REVIEW.md:8`), the table of lenses (`REVIEW.md:26`) and the heading over the conformance and breakage lenses (`REVIEW.md:33`). Raise all three with the maintainer and edit none without their answer. The precondition applies here whatever they choose: the answers are recorded in the hand-back before the first review.
- **Other tickets.** Sweep the tickets that are not handed back for citations of a question an answer changed, report them, and put to the maintainer what becomes of them, as ticket 20's question 36 did.
- **The register.** If an answer would close an entry on `docs/project/open-decisions.md`, or would decide the product's design beyond the specification, stop and ask: a decision record does that, and this ticket writes none.

Out of scope. Do not put, close or reword these:

- Open questions 34 and 35 (`:1518`, `:1519`), which ticket 25 added and no ticket researched. The one exception, for them and for open questions 22, 23 and 24: if the maintainer chooses a new name for core or for confluence in set e, it replaces the word there as everywhere, and nothing else in them changes.
- Open questions 9 and 15, though sets b and a lean on them.
- Every other open question, and `NothingAcrossRuns`.

The rules:

- Nothing open is closed without the maintainer's answer, and the agent answers no question for them.
- A comparable justifies, and the text says "because", only where a research file's own verdict is that its stated reason fits this client. None does here: research 21, 22 and 23 give every fit as "informs", and research 24 gives names and no fit. So every comparable cited "informs". The maintainer chose this strict reading in ticket 15.
- A reason the maintainer gives is theirs: quote it as theirs, and cite no comparable for it.
- No code, no type, no trait, no dependency and no decision record.

**Research file:** none. Cite the four research files for every claim about another system, and research 16's N1 (`research/16-client-shape-and-failure-posture.md`, "N1. Confluence") for what confluence already means elsewhere.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at one key moment: before hand-back, once every set is carried. One reviewer per lens, up to two rounds, on the tool and model `REVIEW.md` prefers. Give the reviewers the research files, research 16's N1, and the answers section of the hand-back with its previews. Questions to put to the reviewers:

1. Does every change to the specification match an answer recorded in the hand-back, and is anything the agent filled in marked "Derived"?
2. Is any open question closed, narrowed or reworded without an answer that says so, and does each "Until decided" clause keep exactly what the specification did before?
3. Does any text this ticket adds or changes say "because" of a comparable?
4. Is every comment that cites a removed or renumbered question, and every count or name the handbook states, still right? If core or confluence was renamed, does the old name survive anywhere it should not?
5. Does each question put, and each option chosen, state the research accurately and completely, with the case against it and its cost? Is any omission material to the choice? Was the shortlist in set e formed by the rule, and does the hand-back show what each test removed?

- [ ] Each question in sets a to e is put to the maintainer, with the research's evidence for and against and an option to leave it open
- [ ] Each answer is recorded verbatim in the hand-back with the text of the preview chosen
- [ ] The specification carries each answer, and nothing the maintainer did not answer is closed or changed
- [ ] No text this ticket adds or changes says "because" of a comparable; each one cited "informs"
- [ ] The shortlist in set e was formed by the rule the maintainer saw, and the hand-back lists what each test removed
- [ ] Every comment citing a removed question, the handbook's count of open questions and the glossary are updated in the same change
- [ ] `CONTEXT.md`, `REVIEW.md`, other tickets and `.scratch/prototype-confluence/` are changed only as the maintainer chose
- [ ] Open questions 9, 15, 34 and 35 are as they were, apart from a new name for core or confluence if one is chosen
- [ ] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, `just check-docs` passes, and `just check` ends green
- [ ] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No code is added

## Review of the draft

This ticket was reviewed as a draft on 2026-12-02 and 2026-12-03, before anyone picked it up. It is not the review the ticket requests above, which is still owed once the sets are carried. The author was Claude Code running Fable 5.2 (`claude-fable-5-2`). The reviewers were Codex running Astra (`gpt-6-astra`), read-only. Each round was triaged by a separate Claude Code subagent running Fable 5.2 that was neither author nor reviewer. The reviewers' files are under `ai_tmp/client-spec-review/26/` and are not tracked.

### Round 1, at `de5234c`

Two reviewers, one with the conformance lens and one with the breakage lens. Neither found a misquotation or a wrong line reference. Findings the two shared are listed once.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| 1 | Set c forced a quiet refusal into an open question, though the maintainer may decide it as "Settled" | Valid | Set c lets a quiet refusal be recorded as "Settled"; the agent defines no part of it |
| 2 | Set d's two questions left branches of the candidates for a preview to fill in | Valid | Set d puts a third kind of question, what the candidate leaves unsettled, with research 22's own sentences |
| 3 | The questions for names could hold more options than a dialog allows, and named no order | Valid; in part for the conformance reviewer's count | Core and confluence are put apart, in the table's order, three to a question, with last questions |
| 4 | Test 1 passes names of parts that were not the installed component | Valid in part: the example given was wrong | Such names are marked; the maintainer's answer 1 below |
| 5 | One name could be chosen for both core and confluence | Valid | The maintainer's answer 2 below |
| 6 | A new name for confluence had no list of what it replaces and broke the scope rule | Valid | The list is added, and the exception under "Out of scope" covers confluence |
| 7 | Set a omitted a declaration with two columns of one name | Valid | Added to set a |
| 8 | The collisions part weighted "Leave it open" | Valid | The sentence is removed; the dependence on open question 15 is stated without weighting an option |
| 9 | The evidence rule shut out research 16's N1, which set e requires | Valid | N1 is permitted as evidence and given to the reviewers |
| 10 | Suspicion: the approval of the shortlist rule is in no tracked file, and the ticket added readings to it | Valid in part | The four readings are disclosed as the author's; the maintainer's answer 3 below |

Three questions went to the maintainer in a dialog on 2026-12-02. Each answer is the label of the option chosen, followed by the text its preview left in this ticket.

1. Does a name pass test 1 when it names a part below what is installed, or is one word of a compound? **"Decide when shown"**: "Whether such a name passes is put to the maintainer when the rule is shown, before any name is put."
2. What happens to a name picked for one of core and confluence where it is on the other's shortlist? **"Ask if it arises"**: "If the maintainer picks for one a name that is on the other's shortlist, put what becomes of it there as a question of its own before going on."
3. Which of the author's four readings of the shortlist rule stand? **"Put when shown"**: "When the rule is shown, show each as the author's and put whether it stands."

### Round 2, at `5dc48cb`

One reviewer with both lenses read the changes since `de5234c` and the whole ticket. It found no misquotation and no wrong line reference.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| 1 | Nothing said how a shortlist is formed if a question about the rule is left open | Valid | No name is put for the word that question bears on, and open question 18 keeps what it says |
| 2 | No question said whether it takes one pick or several, so a repeat need not narrow the list | Valid | Several picks before the last question is added as a fifth reading of the author's, put with the others; the last question takes one and its capacity is stated |
| 3 | A pick before a last question could strike a name from the other shortlist with no way back | Valid | The question is put only if one word is chosen for both in the last questions |
| 4 | The list for confluence omitted the entity fields and their type | Valid | `:175`, `:201`, `:215`, `:228` and `:1124` are added |
| 5 | Suspicion: the approval of the three tests cannot be checked from this repository | Valid in part | The agent says so when the rule is shown, and puts each test as well as each reading |

The fixes to findings 3 and 5 replaced sentences the maintainer had chosen in answers 2 and 3, so both went back to the maintainer in a dialog on 2026-12-03, each with the chosen sentence and its replacement as the options.

4. Round 2 found that the sentence chosen in answer 2 can strike a name from the other shortlist at an early pick, with no way back. Which text should the ticket hold? **"Ask at the last questions"**: "A pick before a last question changes nothing on the other shortlist. Whichever last question is put second, the description of a name the first one chose says so and quotes the glossary's sentence. If the maintainer chooses one word for both, put which of the two takes it as a question of its own; until that is answered neither rename is carried, and open question 18 keeps what it says."
5. A fix widened the sentence chosen in answer 3 so that the rule's three tests are put too. Which text should the ticket hold? **"Tests and readings"**: "When the rule is shown, say that the three tests are from that plan, which a reader of this repository cannot check, show each reading as the author's, and put whether each test and each reading stands."

Answers 4 and 5 replace the sentences quoted in answers 2 and 3.

### Open points

- Round 2 was the last of the two rounds, so its fixes to set e's rule and to "More names than a dialog holds" were read by no reviewer. That includes the fifth reading, several picks to a question before the last, which is the author's.
- The plan that named the rule's three tests is in no tracked file. No reviewer or triager could check it.
