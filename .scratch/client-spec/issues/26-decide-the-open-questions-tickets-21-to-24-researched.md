# 26: Decide the open questions tickets 21 to 24 researched

**Status:** handed back on 2026-12-05: answers recorded and carried into the specification, reviewed in two rounds, no code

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
- [x] The specification carries each answer, and nothing the maintainer did not answer is closed or changed
- [x] No text this ticket adds or changes says "because" of a comparable; each one cited "informs"
- [ ] The shortlist in set e was formed by the rule the maintainer saw, and the hand-back lists what each test removed
- [x] Every comment citing a removed question, the handbook's count of open questions and the glossary are updated in the same change
- [x] `CONTEXT.md`, `REVIEW.md`, other tickets and `.scratch/prototype-confluence/` are changed only as the maintainer chose
- [x] Open questions 9, 15, 34 and 35 are as they were, apart from a new name for core or confluence if one is chosen
- [x] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, `just check-docs` passes, and `just check` ends green
- [x] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added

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

## Hand-back

### The maintainer's answers

Each question was put with `AskUserQuestion`. Each is recorded here as the question put, the option chosen, the text of its preview, which is the exact text the option leaves in the specification, and any note the maintainer added, all verbatim, except where a note beside an answer says a preview was not kept (answer 26) or there was none (question 69, which no option answered). The other options are named after each answer. The baseline `just check` on the untouched worktree failed at once, with `check: bg-project-check: command not found`, since the fresh worktree had no `.pixi`. After `just sync` and `just install-allium`, which the plan the maintainer approved authorised, it stopped at `fuzz-build` with "error: no such command: `fuzz`"; question 3 below is about that.

#### Set a: what makes a declaration valid (ticket 21), 2026-12-03

Dialog 1, three questions. The character set and case were left for a later dialog, since question 1's answer shapes them.

1. **Open question 20, one rule for every kind of name.** "Open question 20, names, part 1 (ticket 26, set a): does ONE rule govern table, namespace and column names alike (which characters a name may hold, and whether its case is folded), or may each kind of name have its own rule? Research 21 found both. BigQuery folds case in column names but not in dataset or table names, and allows only ASCII-like column names but letters of any script, dashes and spaces in table names. OpenTelemetry folds case in instrument names (otel-2) and keeps it in attribute keys (otel-4). No reason was found for the difference in either. Not known: what the collector or the final store accepts, or whether names are compared with case folded anywhere downstream. No comparable justifies an answer. The character set and case themselves come in a later dialog, since this answer shapes them."
   - **Answer:** "One rule for all". Its description: "Research 21 names no comparable for this choice; it reports only the two that differ. Cost: table and column names can't differ in what they allow, if the collector or a store treats them differently. The rule itself stays open." Its preview:

     ```text
     open question "20. What makes a declaration valid: which table,
     namespace and column names are allowed, which columns may form a
     keyed table's key and whether their order matters, and what
     happens to a column name that collides with a field the client
     adds? Settled: one rule says which characters a name may hold
     and whether its case is folded, for table, namespace and column
     names alike; the rule itself is open. Until decided, the only
     declarations refused are one that omits the tenant scope and
     one that conflicts with an earlier declaration."
     ```

   - The other options were "A rule per kind" and "Leave it open".
2. **Open question 20, two columns of one name.** "Open question 20, names: is a declaration that lists two columns of one name refused? Research 21 found the specification does not say, "though columns are known by their names" (ticket 20 decided columns carry no ids). Columns are a set of (name, type, required), so two columns of one name with different types are two members of it. Refused by: PostgreSQL (pg-7), DuckDB, Paimon (paimon-3), client_golang for label names (prom-7), ClickHouse unless switched off, Iceberg by holding a set. Not refused: client_python's label names (read, not run). Research 21 quotes no stated reason for either choice; no comparable justifies. Not known: what the collector or the final store accepts. Today such a declaration is refused only if it repeats an existing table's namespace and name with a difference."
   - **Answer:** "Refused". Its description: "Informs: PostgreSQL, DuckDB, Paimon, client_golang, ClickHouse, Iceberg; no stated reason. Cost: a third cause of refusal, so 'when the check runs' is then put, and set c says research 23's verdict covers only today's two causes. LoudFailure as written covers every refusal. The rules don't model it yet." Its preview:

     ```text
     open question "20. What makes a declaration valid: which table,
     namespace and column names are allowed, which columns may form a
     keyed table's key and whether their order matters, and what
     happens to a column name that collides with a field the client
     adds? Settled: a declaration that lists two columns of one name
     is refused. The rules do not model that refusal: until decided,
     the only declarations refused are one that omits the tenant
     scope and one that conflicts with an earlier declaration."
     ```

   - The other options were "Not refused" and "Leave it open".
   - **Correction (adversarial review, round 1):** the list of comparables that refuse was taken from research 21's bullet on a key column that repeats (PostgreSQL pg-7, Paimon paimon-3, ClickHouse's repeated key expression, Iceberg's identifier fields), which is a different check. Research 21's evidence for two columns of one name is PostgreSQL (`heap.c`), DuckDB (Inferred, for names differing only in case), Iceberg (`IndexByName.java`), SQLite, Avro, BigQuery, Delta and client_golang's label names (prom-7), against OpenTelemetry's repeated attribute key, which is not refused (otel-8), and client_python's label names (read, not run). The question was put again as question 62.
    - **Correction (adversarial review, round 2, 2026-12-05):** the evidence for two columns of one name also includes Paimon, which refuses duplicate column names, compared exactly (research 21, C7). DuckDB refuses duplicate columns as each is added to the column list, and names differing only in case by inference from its case-insensitive map (research 21, C10), so "for names differing only in case" narrowed DuckDB. Both point the way answer 62 went. The answer stands.
3. **Not a specification question: `just install-tools`.** "Not a specification question. The baseline `just check` on the untouched worktree, after the authorised `just sync` and `just install-allium`, stops at fuzz-build: "error: no such command: `fuzz`". cargo-fuzz 0.13.2 is pinned in tools.txt and installed only by `just install-tools`, a network recipe the plan did not authorise. It also installs cargo-hack, cargo-release, rustqual (may compile from source) and the Python 3.11.18 floor interpreter into the gitignored .tools/. The hand-back needs `just check` green. May I run `just install-tools`?"
   - **Answer:** "Run it now".
   - The other option was "Not now".

Dialog 2, four questions. Each preview showed open question 20 as dialog 1 left it, with only its own option applied, and the questions said that the answers would be combined and shown again before anything was carried.

4. **Open question 20, which characters a name may hold.** "Open question 20, names: which characters may a name hold? You settled one rule for table, namespace and column names. Research 21 reports: ASCII letters, digits and underscores, or close (Avro's spec avro-1, Protocol Buffers pb-1, OpenTelemetry instrument names otel-2, BigQuery column names bq-1, ClickHouse unquoted); letters of any script, digits, _ and $ (PostgreSQL unquoted); letters, marks, numbers, connectors, dashes and spaces of any script (BigQuery table names); any string or any UTF-8 (Prometheus since 3.0 prom-1, OpenTelemetry attribute keys, Iceberg, Arrow, Parquet, quoted identifiers in PostgreSQL, DuckDB, ClickHouse); a list of refused characters (Delta, unless column mapping is on); wider by an option (BigQuery's flexible column names); wider than its own spec (Avro's Java default). Some consumers rewrite a name they can't take instead (Prometheus, OpenTelemetry's export to Prometheus, Iceberg's names in Avro files). Stated reasons for narrow: interoperation with other languages and tools (avro-9, whose author later proposed accepting names liberally, avro-15; pb-10), compatibility with every backend (otel-29). For wide: holding names other systems produce (prom-21); rewriting to fit cannot be undone and makes names collide (prom-22); schemas from other systems pass through (avro-14); OpenTelemetry Rust's switch, for names users can't easily change (otel-31; opposed, otel-34). Delta's reason (Parquet refuses them, delta-6) is disputed. Each reaches this client only through what the collector or a store accepts, which is not known (Inferred). No comparable justifies. If you pick a set, which set (ASCII or any script) comes in a later dialog. Each preview shows only this answer applied; the four answers here are combined and shown to you before anything is carried."
   - **Answer:** "An allowed set". Its description: "Informs: Avro, Protocol Buffers, OTel instrument names, BigQuery, ClickHouse, PostgreSQL unquoted; reasons: interoperation, every backend. Cost: a name from another system may not fit; a new cause of refusal. Which set comes later." Its preview:

     ```text
     open question "20. What makes a declaration valid: which table,
     namespace and column names are allowed, which columns may form a
     keyed table's key and whether their order matters, and what
     happens to a column name that collides with a field the client
     adds? Settled: one rule says which characters a name may hold
     and whether its case is folded, for table, namespace and column
     names alike: a name may hold only the characters of an allowed
     set, and a declaration with a name outside it is refused; which
     set, and the rest of the rule, are open; and a declaration that
     lists two columns of one name is refused. The rules do not model
     these refusals: until decided, the only declarations refused are
     one that omits the tenant scope and one that conflicts with an
     earlier declaration."
     ```

   - The other options were "All but a refused list", "Any characters" and "Leave it open".
5. **Open question 20, case.** "Open question 20, names: is a name's case folded? Research 21: compared with case kept: Prometheus (prom-4), Avro (avro-2), OpenTelemetry attribute keys (otel-4), Paimon (read from the code, not run), ClickHouse (Inferred), PostgreSQL quoted names. Folded when compared, spelling kept: OpenTelemetry instrument names keep the first spelling seen (otel-2, otel-3; why: least surprising, otel-22), DuckDB keeps the written spelling (duck-1, duck-2; why: tools that compare with case kept, duck-3). Folded, spelling not read: BigQuery columns, Delta (read from the code), SQLite (Inferred). Folded to one case on input: PostgreSQL unquoted (pg-1; Unicode folding left out for want of infrastructure, pg-13), the OpenTelemetry Python SDK. Left to the reader: Iceberg. SQLite left Unicode out of upper() and lower() as its rules were in flux (sqlite-15; that this extends to names is Inferred). Today the rules compare names as written. If the local databases were DuckDB (a leaning) and its tables and columns were the declared ones one for one, which nothing decides, two names differing only in case could not both be created (duck-1; Inferred, conditional). Not known: whether anything downstream folds case. No comparable justifies."
   - **Answer:** "Leave it open". Its description: "Nothing more is decided about case. The rules go on comparing names as written, as an interim." Its preview:

     ```text
     open question "20. What makes a declaration valid: which table,
     namespace and column names are allowed, which columns may form a
     keyed table's key and whether their order matters, and what
     happens to a column name that collides with a field the client
     adds? Settled: one rule says which characters a name may hold
     and whether its case is folded, for table, namespace and column
     names alike, and the rule itself is open; and a declaration that
     lists two columns of one name is refused. The rules do not model
     that refusal: until decided, the only declarations refused are
     one that omits the tenant scope and one that conflicts with an
     earlier declaration."

     (as dialog 1 left it)
     ```

   - **Note:** "If we were to use duckdb or apache datafusion what would be the recomended choice?  That would result in the fewest surprises for the user."
   - The other options were "Kept", "Folded when compared" and "Folded on input".
6. **Open question 20, length.** "Open question 20, names: is a name's length limited? Research 21: a limit whose breach is an error, the instrument returned or not as the SDK chooses: OpenTelemetry at 255 (otel-2, otel-13; why the limit was raised, otel-23). A stated maximum, the outcome above it not read: BigQuery column names at 300 characters (bq-2), table names at 1,024 UTF-8 bytes. Cut short with a notice: PostgreSQL at 63 bytes (pg-3, pg-4; one byte under its stored size for a trailing zero byte, pg-16, which concerns its catalogue, where this client's storage is private). No limit in the model: Prometheus. The reasons fit only through what the collector or a store accepts, which is not known (Inferred). No comparable justifies. In every option the value of a limit and its unit stay open."
   - **Answer:** "A limit, refused above". Its description: "Informs: OpenTelemetry (otel-23), BigQuery's stated maxima. Cost: a new cause of refusal; the limit is still to choose." Its preview:

     ```text
     open question "20. What makes a declaration valid: which table,
     namespace and column names are allowed, which columns may form a
     keyed table's key and whether their order matters, and what
     happens to a column name that collides with a field the client
     adds? Settled: one rule says which characters a name may hold
     and whether its case is folded, for table, namespace and column
     names alike, and the rule itself is open; a declaration with a
     name longer than a limit is refused, and the limit and its unit
     are open; and a declaration that lists two columns of one name
     is refused. The rules do not model these refusals: until
     decided, the only declarations refused are one that omits the
     tenant scope and one that conflicts with an earlier declaration."
     ```

   - The other options were "Cut short at a limit", "No limit" and "Leave it open".
7. **Open question 20, reserved words.** "Open question 20, names: are some words reserved, so that a name may not be one? Research 21: a primitive's name may not name a type (Avro). A key word must be quoted (PostgreSQL, DuckDB, ClickHouse). Many key words may be used unquoted where the parse allows (SQLite; why: so old schemas keep working, sqlite-14). Each reserves words of the system's own language; this client defines no query or schema language, so none has a counterpart in the specification (the agent's reading). A column name that collides with a field the client adds is a separate part, put later. No comparable justifies."
   - **Answer:** "Some words reserved". Its description: "Informs: Avro, and the SQL systems' key words. Cost: a new cause of refusal, and which words is still to choose with no language here to draw them from." Its preview:

     ```text
     open question "20. What makes a declaration valid: which table,
     namespace and column names are allowed, which columns may form a
     keyed table's key and whether their order matters, and what
     happens to a column name that collides with a field the client
     adds? Settled: one rule says which characters a name may hold
     and whether its case is folded, for table, namespace and column
     names alike, and the rule itself is open; a declaration with a
     name that is a reserved word is refused, and which words are
     reserved is open; and a declaration that lists two columns of
     one name is refused. The rules do not model these refusals:
     until decided, the only declarations refused are one that omits
     the tenant scope and one that conflicts with an earlier
     declaration."
     ```

   - The other options were "No key word reserved" and "Leave it open".

Before dialog 3, the note on question 5 was taken as a decision the maintainer found unclear. It need not be decided now. Astra (Codex, `gpt-6-astra`, read-only, session `01a23ffd-04f1-7f52-ba3b-fcc811f85dce`) and Neon (`agy`, `gemini-4-neon-high`, conversation `ae923c03-cb25-4c93-a16d-47d2f73f8a0c`) were each given one neutral prompt and asked for advice only. Neon ran in `agy`'s default mode, from a scratch directory outside the worktree, with writes denied in `--settings` and its permission prompts not skipped; the prompt's hash and `git status` were the same afterwards. What each said is summarised in question 9 below as it was put. Neither answer is from the research files, so the specification cites neither.

Dialog 3, four questions.

8. **Open question 20, which allowed set.** "Open question 20, names: which allowed set may a name hold? You chose an allowed set. Research 21: a grammar of ASCII letters, digits and underscores, or close to it (Avro's spec avro-1, Protocol Buffers pb-1, OpenTelemetry instrument names otel-2, BigQuery column names bq-1, ClickHouse unquoted). Letters of any script, digits, underscores and $ (PostgreSQL unquoted). Letters, marks, numbers, connectors, dashes and spaces of any script (BigQuery table names). Reasons stated for a narrow, ASCII set: interoperation with other languages and tools (avro-9, whose author later proposed accepting names liberally, avro-15; pb-10, enforced by default from Edition 2024, pb-11) and compatibility with every backend (otel-29). No reason was found for an any-script grammar. Each reason reaches this client only through what the collector or a store accepts, which is not known (Inferred). No comparable justifies. Each preview shows open question 20 with the four answers of dialog 2 combined (the joining words are mine, put for your confirmation at the end of set a) and only this answer applied."
   - **Answer:** "ASCII letters, digits, _". Its description: "Informs: Avro, Protocol Buffers, OTel instrument names, BigQuery columns, ClickHouse unquoted; reasons: interoperation (avro-9, pb-10), every backend (otel-29). Cost: names in other scripts are refused. Further detail of the grammar stays open." Its preview:

     ```text
     open question "20. What makes a declaration valid: which table,
     namespace and column names are allowed, which columns may form a
     keyed table's key and whether their order matters, and what
     happens to a column name that collides with a field the client
     adds? Settled: one rule says which characters a name may hold
     and whether its case is folded, for table, namespace and column
     names alike: a name may hold only ASCII letters, digits and
     underscores, and any further detail of that grammar, and whether
     case is folded, are open. A declaration is refused if a name in
     it holds any other character, is longer than a limit, or is a
     reserved word; the limit and its unit, and which words are
     reserved, are open. A declaration that lists two columns of one
     name is refused. The rules do not model these refusals: until
     decided, the only declarations refused are one that omits the
     tenant scope and one that conflicts with an earlier declaration."
     ```

   - The other options were "Letters of any script" and "Leave it open".
9. **Open question 20, case, put again with advice.** "Open question 20, case, put again with advice. Your note asked which choice gives the fewest surprises under DuckDB or Apache DataFusion. It need not be decided now: the rules compare names as written meanwhile, and nothing else in set a depends on it. Research 21 covers DuckDB (folded when compared, written spelling kept, duck-1, duck-2; reason: tools that compare with case kept, duck-3) and not DataFusion. Astra (Codex, gpt-6-astra) and Neon (agy, gemini-4-neon-high) were asked neutrally. They AGREE: under DuckDB mapped one for one, 'folded when compared, spelling kept' fits best, since DuckDB can't hold two names differing only in case even when quoted; under DataFusion, 'kept' fits best, since it lowercases only unquoted SQL identifiers and its programmatic layer keeps case; nothing forces a decision now, but settle it before the API, stored data or the collector contract depends on it; if folding, name the algorithm (ASCII or Unicode). They DIFFER: Astra would keep 'kept' provisionally and map names inside the private store if DuckDB is chosen. Neon says folding now is the cheaper bet to be wrong with: it can be relaxed later without breaking callers, while 'kept' followed by DuckDB forces a mapping layer. Neon adds that an allowed set without upper case would remove the question. Astra says it checked the engines' documentation; Neon says its engine details came from search summaries and are unverified. None of this is from the research files, so the specification would cite no comparable for it."
   - **Answer:** no option was selected.
   - **Note:** "I guesss this, if it is the most well aligned with our goals? Can you help me to better understand through visuals"
   - The options were "Kept", "Folded when compared", "Folded on input", "Leave it open".
10. **Open question 20, a float column in a key.** "Open question 20, keys: may a float column be part of a keyed state table's key? Research 21: may be a key in PostgreSQL (which orders NaN so that it can be, pg-12), Paimon (Inferred), DuckDB (Inferred), ClickHouse's sorting key, OpenTelemetry attribute values (Inferred). May not in Iceberg (reason: implementations 'would probably have bugs handling signalling NaN values and -0', ice-10), BigQuery, Protocol Buffers' map keys and ClickHouse's partition key (no reason found for those three). Here a key identifies a slot through same_key, a black box whose treatment of NaN and -0 the specification does not define; Iceberg's reason fits only if same_key or something downstream would compare floats inconsistently (Inferred). How Paimon, DuckDB and ClickHouse treat NaN and -0 in keys was not examined. No comparable justifies. If allowed, how same_key treats NaN and -0 is put in a later dialog."
    - **Answer:** "May not". Its description: "Informs: Iceberg (ice-10), BigQuery, Protocol Buffers' map keys. Cost: a new cause of refusal; a table keyed by a float measure must key it otherwise." Its preview:

      ```text
      open question "20. ... adds? Settled: [names, as the answers
      above leave them] ... A declaration that lists two columns of one
      name is refused, and so is one whose key holds a float column.
      The rules do not model these refusals: until decided, the only
      declarations refused are one that omits the tenant scope and one
      that conflicts with an earlier declaration."

      (The opening and the names part are those of the other answers.
      The whole text is shown for confirmation at the end of set a.)
      ```

    - The other options were "May be in a key" and "Leave it open".
11. **Open question 20, a json column in a key.** "Open question 20, keys: may a json column be part of a keyed state table's key? Research 21: may not in Iceberg (not primitive; read from the code, not run), Paimon's variant (reason: a key type without a comparator fails at runtime, paimon-11), Delta's partition columns (reason: not comparable, delta-2, about partition columns, not keys), BigQuery's JSON, PostgreSQL's json (Inferred). May in PostgreSQL's jsonb (read from the code, not run), DuckDB (Inferred; compared as text, so whitespace and key order count), OpenTelemetry map values (Inferred). The specification doesn't define how same_key compares JSON; paimon-11 fits only if same_key could fail for one of the seven types, which it doesn't say (Inferred). No comparable justifies. If allowed, how same_key compares JSON (as text or by value) is put in a later dialog."
    - **Answer:** "May not". Its description: "Informs: Iceberg, Paimon (paimon-11), Delta (delta-2), BigQuery, PostgreSQL json. Cost: a new cause of refusal; a table keyed by a document must key it otherwise." Its preview:

      ```text
      open question "20. ... adds? Settled: [names, as the answers
      above leave them] ... A declaration that lists two columns of one
      name is refused, and so is one whose key holds a json column.
      The rules do not model these refusals: until decided, the only
      declarations refused are one that omits the tenant scope and one
      that conflicts with an earlier declaration."

      (The opening and the names part are those of the other answers.
      The whole text is shown for confirmation at the end of set a.)
      ```

    - The other options were "May be in a key" and "Leave it open".

Before dialog 4, the page "Name case options" was published as a private artifact, https://claude.ai/artifact/WWEj5twk3wyBCuD83yQcFM, at the maintainer's request for visuals. It traces one example declaration through each option on case, shows the advisers' fit for DuckDB and DataFusion, what a later change costs, and each option against the standing guidance in `CONTEXT.md`, and recommends none. Its source is not tracked.

Dialog 4, four questions.

12. **Open question 20, case, put a third time.** "Open question 20, case, put a third time. On the last attempt you wrote "I guesss this, if it is the most well aligned with our goals?" and asked for visuals, and no option was selected, so I can't tell which option "this" meant. The page https://claude.ai/artifact/WWEj5twk3wyBCuD83yQcFM traces one example through each option. It shows the advisers' fit for DuckDB and DataFusion, what changing your mind later costs, and how each option sits against the standing guidance in CONTEXT.md, without recommending one. In short: Kept is today's rule and fits DataFusion, but moving to folding later is the breaking direction. Folded when compared fits DuckDB, keeps the declared spelling, and, with names now limited to ASCII, needs only A-Z onto a-z. Folded on input loses the spelling. Leaving it open changes nothing; both advisers say to settle it before the API, stored data or the collector depends on names. No comparable justifies any option."
    - **Answer:** "Leave it open". Its description: "Case stays open; names are compared as written meanwhile." Its preview:

      ```text
      open question "20. What makes a declaration valid: which table,
      namespace and column names are allowed, which columns may form a
      keyed table's key and whether their order matters, and what
      happens to a column name that collides with a field the client
      adds? Settled: one rule says which characters a name may hold
      and whether its case is folded, for table, namespace and column
      names alike: a name may hold only ASCII letters, digits and
      underscores, and any further detail of that grammar, and whether
      case is folded, are open. A declaration is refused if a name in
      it holds any other character, is longer than a limit, or is a
      reserved word; ..."

      (the rest as the other answers leave it)
      ```

    - The other options were "Kept", "Folded when compared" and "Folded on input".
13. **Open question 20, the other key types.** "Open question 20, keys: may boolean, integer, text, bytes and timestamp columns form a key? You refused float and json. Research 21: boolean is allowed by every comparable that lists key types (Iceberg, read from the code and questioned and kept, ice-13; BigQuery; Protocol Buffers' map keys; PostgreSQL, read from the code; Paimon, DuckDB and OpenTelemetry attribute values, Inferred). Bytes is allowed by all of those but Protocol Buffers' map keys (no reason found). Timestamp is allowed by Iceberg, PostgreSQL and BigQuery, and by Paimon and DuckDB (Inferred). Protocol Buffers' map keys admit only integral and string types (pb-4). OpenTelemetry's attribute values have no timestamp type. Research 21 records no comparable that refuses integer or text. No comparable justifies."
    - **Answer:** "Integer and text only". Its description: "Informs: Protocol Buffers' map keys (pb-4); no reason found. Cost: a table keyed by a flag, an id in bytes or a time must key it otherwise; a further cause of refusal." Its preview:

      ```text
      open question "20. ... adds? Settled: [names, as the answers
      above leave them] ... A declaration that lists two columns of one
      name is refused, and so is one whose key holds a column that is
      not integer or text. The rules do not model these refusals:
      until decided, the only declarations refused are one that omits
      the tenant scope and one that conflicts with an earlier
      declaration."

      (The whole text is shown for confirmation at the end of set a.)
      ```

    - The other options were "All five may" and "Leave it open".
    - **Correction (adversarial review, round 1):** research 21 reports that Protocol Buffers' map keys allow boolean and refuse only bytes and floating point (pb-4), so "Integer and text only" has no comparable that refuses boolean or timestamp, and "Informs: Protocol Buffers' map keys (pb-4)" fits only the refusal of bytes. The question was put again as question 63.
    - **Correction (adversarial review, round 2, 2026-12-05):** this correction overstated pb-4. pb-4 reads "any integral or string type (so, any scalar type except for floating point types and `bytes`)"; "including `bool`" is research 21's own sentence, not pb-4's. Research 21 also says, in its paragraph on timestamp, that Protocol Buffers' map keys admit only integral and string types, and protobuf has no timestamp scalar, so "no comparable refuses timestamp" holds only as "none is shown refusing it with a reason". It also records that Iceberg's reviewers questioned boolean keys and kept them (ice-13). Answer 63 is the answer that stands.
14. **Open question 20, the order of a key's columns.** "Open question 20, keys: does the order of a key's columns matter to whether two declarations' keys are the same? Today a key is a list, "compared as written, order included, until open question 20 is decided" (the comment above TableDefinition), so a key of (a, b) and one of (b, a) make two declarations differ, and the second is refused as a conflict. Whether two rows share a slot compares their values column by column through same_key, which order does not change (the agent's reading). Research 21: a set, order not kept, in Iceberg's identifier fields and the label or attribute sets of Prometheus (prom-8) and OpenTelemetry (otel-5). A list whose order sets the sort order on disk or an index's use in ClickHouse (ch-9), PostgreSQL (for the index, not uniqueness, Inferred) and Paimon (not confirmed). No source read gives order a role in whether two keys are the same (Inferred). No comparable justifies."
    - **Answer:** "Order does not matter". Its description: "Informs: Iceberg, Prometheus (prom-8), OpenTelemetry (otel-5). Cost: the key becomes a set in the specification (a type change in a value, not code); order can't later carry meaning without a change." Its preview:

      ```text
      In value TableDefinition:

          key: Set<String>

      with its comment:

      -- ... The key is the set of key column names of
      -- a keyed state table, and is empty for every other kind: two
      -- declarations that list the same key columns in a different
      -- order are identical. ...

      and in open question 20, Settled: "... the order of a key's
      columns does not matter ..." (the whole text shown for
      confirmation at the end of set a).
      ```

    - The other options were "Order matters" and "Leave it open".
15. **Open question 20, a key column must be declared.** "Open question 20, keys: must every key column be one of the table's declared columns? Research 21 found the specification does not say. Today a declaration whose key names a column it does not declare is not refused, and how same_key would read it is not defined. Research 21: a key column must be declared in PostgreSQL (pg-6), DuckDB, Paimon (paimon-4) and Iceberg (Schema.java L165-L168). It reports no comparable that allows an undeclared key column, and quotes no stated reason. No comparable justifies."
    - **Answer:** "Must be declared". Its description: "Informs: PostgreSQL, DuckDB, Paimon, Iceberg; no stated reason. Cost: a further cause of refusal." Its preview:

      ```text
      open question "20. ... adds? Settled: [names and key types, as
      the answers above leave them] ... A declaration is refused if its
      key names a column it does not declare. The rules do not model
      these refusals: until decided, the only declarations refused are
      one that omits the tenant scope and one that conflicts with an
      earlier declaration."

      (The whole text is shown for confirmation at the end of set a.)
      ```

    - The other option was "Leave it open".

Dialog 5, four questions, 2026-12-04.

16. **Open question 20, a key column named twice.** "Open question 20, keys: what becomes of a declaration that names one key column twice? You made the key a set, so in the specification a key cannot hold a column twice, but a declaration may still list one twice. Research 21 found the specification doesn't say. A column may not repeat in PostgreSQL (pg-7), DuckDB, Paimon (paimon-3), client_golang for label names (prom-7), ClickHouse unless switched off, and Iceberg, which holds a set. Not refused: client_python's label names (read, not run). No stated reason is quoted for either choice. No comparable justifies."
    - **Answer:** "Refused". Its description: "Informs: PostgreSQL, DuckDB, Paimon, client_golang, ClickHouse; no stated reason. Cost: a further cause of refusal, for what may be a slip." Its preview:

      ```text
      open question "20. ... adds? Settled: [names and keys, as the
      answers above leave them] ... A declaration is refused if its key
      names a column it does not declare, or names one column twice.
      The rules do not model these refusals: until decided, the only
      declarations refused are one that omits the tenant scope and one
      that conflicts with an earlier declaration."

      (The whole text is shown for confirmation at the end of set a.)
      ```

    - The other options were "Taken once" and "Leave it open".
17. **Open question 20, an optional key column.** "Open question 20, keys: may a key column be optional (absent from a row)? Research 21 found the specification doesn't say. Refused: Iceberg (reasons: to avoid null values in identifiers, ice-5; SQL's null semantics and 'the ambiguity', ice-11, ice-12), ClickHouse by default (the maintainer cites 'multiple potential complications', ch-6, and issues once Nullable was allowed in an index, ch-7). Made required: PostgreSQL (pg-5), DuckDB (duck-4), Paimon by default (paimon-6), SQLite's WITHOUT ROWID and STRICT tables. Allowed: SQLite's ordinary tables, where absent keys are distinct from each other (sqlite-8; reason: compatibility with existing files, sqlite-5, sqlite-6); Paimon by an option, where they are equal (paimon-7; reason: upstream systems produce null key parts, paimon-12); ClickHouse by a setting. BigQuery defines keys as not NULL and never checks. Each reason reaches this client only through what same_key does with an absent value, which the specification doesn't define (Inferred). No comparable justifies. If allowed, how same_key treats an absent value is put later."
    - **Answer:** "Refused". Its description: "Informs: Iceberg (ice-5, ice-11, ice-12), ClickHouse (ch-6, ch-7). Cost: a further cause of refusal; the developer must mark key columns required." Its preview:

      ```text
      open question "20. ... adds? Settled: [names and keys, as the
      answers above leave them] ... A declaration is refused if its key
      holds an optional column. ..."

      (The whole text is shown for confirmation at the end of set a.)
      ```

    - The other options were "Made required", "Allowed" and "Leave it open".
18. **Open question 20, an empty key.** "Open question 20, keys: may a keyed state table's key be empty? Research 21 found the specification says the key "is empty for every other kind" and doesn't say whether a keyed state table's key may be empty; DeclareTable refuses no declaration for its key. Of the comparables read, only SQLite declares a kind of table apart from its key, and a WITHOUT ROWID table must have one (sqlite-13). In the others an empty key means a table without one (Iceberg, ClickHouse ch-2, Paimon's append table, PostgreSQL; the mapping is the researcher's). With an empty key, every row of a keyed state table would share one slot per tenant marking: one latest value per tenant (the agent's reading of same_key). No comparable justifies."
    - **Answer:** "Refused". Its description: "Informs: SQLite's WITHOUT ROWID tables (sqlite-13). Cost: a further cause of refusal; a table of one latest value per tenant must key it on a constant column." Its preview:

      ```text
      open question "20. ... adds? Settled: [names and keys, as the
      answers above leave them] ... A declaration of a keyed state
      table with an empty key is refused. ..."

      (The whole text is shown for confirmation at the end of set a.)
      ```

    - The other options were "Allowed: one slot" and "Leave it open".
19. **Open question 20, collisions with the fields the client adds.** "Open question 20, collisions: what happens to a column whose name is that of a field the client adds? In the specification's hand-over, each row carries its table's namespace and name, its position, observed_time, attribution and tenant BESIDE row.values, not inside it (surface HandOver). Research 21: whether those fields and the columns meet in one set of names depends on the hand-over's form and on how the collector or a store lays them out. Not known: the hand-over's form (open question 15 settles only that it is pushed, and is not put here); what the collector does with a row. Comparables: refused (PostgreSQL's system columns pg-8, Paimon paimon-1, Delta's change feed delta-3, Prometheus's le, quantile and __ prom-9, prom-10, prom-2, BigQuery's prefixes, Elasticsearch's metadata fields es-1); the user's column hides the system's (SQLite and DuckDB rowid, ClickHouse virtual columns, Spark); one side renamed (Prometheus server prom-14, Spark spark-3, Delta row tracking delta-4, BigQuery); merged or left out (OpenTelemetry otel-9, otel-10; Hudi); not checked (Iceberg, by ids). Stated reasons: the system defines the name itself (pg-8, prom-9, prom-10, delta-3); a user's column made the system's unreachable (spark-3); a prefix keeps them apart (pg-15, ch-4). Each fits only if the fields and columns meet in one set of names (Inferred). No comparable justifies."
    - **Answer:** "Refused". Its description: "Informs: PostgreSQL, Paimon, Delta, Prometheus, BigQuery, Elasticsearch (pg-8, prom-9, delta-3). Cost: a further cause of refusal for a name that may never meet the field it is named like; which names count follows the hand-over's form." Its preview:

      ```text
      open question "20. ... adds? Settled: [names and keys, as the
      answers above leave them] ... A declaration is refused if a column
      has the name of a field the client adds to each row it hands
      over; which names those are follows the hand-over's form (open
      question 15). ..."

      (The whole text is shown for confirmation at the end of set a.)
      ```

    - The other options were "Not refused" and "Leave it open".

Dialog 6, one question. Each preview showed open question 20 whole, as the answers so far compose it.

20. **Open question 20, when the check runs.** "Open question 20, when the check runs. Your answers added causes of refusal: a name's characters, length and reserved words; two columns of one name; a key holding a column that isn't integer or text, an optional column, an undeclared column, a column named twice, or nothing for a keyed state table; and a column named like a field the client adds. Today's two refusals are checked when a table is declared. Research 21: at declaration in PostgreSQL (pg-10), DuckDB, Paimon (reason: fail at creation rather than at runtime, paimon-11), Iceberg's identifier rules (ice-7), Avro at parse (avro-13), Protocol Buffers at compile, client_python and OpenTelemetry Python at construction (otel-15), OpenTelemetry Go at construction, reported beside a working instrument (otel-14). Reported at registration: client_golang (prom-16). At first use: client_golang's le check, Iceberg's clash by case. Downstream: the Prometheus server, OpenTelemetry's exporters. Can be switched off: Avro (avro-10, avro-11: read data already written), ClickHouse, Delta, Protocol Buffers, and OpenTelemetry Rust's name check per build (reason: names users can't easily change whose back ends accept them, otel-31, otel-33, otel-32; opposed by a contributor, otel-34). Not switchable: PostgreSQL, DuckDB, Paimon, Iceberg. Whether a refusal is loud for a declaration made during a run is set c's, not this question's. No comparable justifies."
    - **Answer:** "At declaration". Its description: "Informs: PostgreSQL, DuckDB, Paimon (paimon-11), Iceberg, Avro, Protocol Buffers, the OTel SDKs. Cost: none beyond the refusals themselves; a name the developer can't change has no way through." Its preview:

      ```text
      open question "20. What makes a declaration valid: which table,
      namespace and column names are allowed, which columns may form a
      keyed table's key and whether their order matters, and what
      happens to a column name that collides with a field the client
      adds? Settled: one rule says which characters a name may hold
      and whether its case is folded, for table, namespace and column
      names alike: a name may hold only ASCII letters, digits and
      underscores, and any further detail of that grammar, and whether
      case is folded, are open. The order of a key's columns does not
      matter. A declaration is refused, when it is made, if a name in
      it holds any other character, is longer than a limit, or is a
      reserved word; if it lists two columns of one name; if its key
      holds a column that is not integer or text, or an optional
      column, names a column it does not declare, or names one column
      twice; if it declares a keyed state table with an empty key; or
      if a column has the name of a field the client adds to each row
      it hands over. The limit and its unit, which words are reserved,
      and which names the client's fields have, which follows the
      hand-over's form (open question 15), are open. The rules do not
      model these refusals: until decided, the only declarations
      refused are one that omits the tenant scope and one that
      conflicts with an earlier declaration."

      (The joining words are mine; the next dialog asks you to
      confirm the whole text, the comments it changes, and whether
      the question's opening is narrowed.)
      ```

    - The other options were "At declaration, switchable" and "Leave it open".

Dialog 7, one question: the whole of set a, put for confirmation before it was carried.

21. **Set a, confirmed before it was carried.** "Set a, confirm before it is carried. The previews show every edit set a makes to docs/specs/transect-client.allium, whole. The joining words are mine. Three edits are the same in both options: the key becomes a set (your answer 14); one sentence is added to the comment above DeclareTable, pointing to open question 20's settled refusals; and open question 20's Settled text is composed from answers 1, 2, 4, 6, 7, 8 and 10 to 20. Case (answer 12) stays open, and so does what answer 3 didn't touch. The only difference between the options is open question 20's opening: kept as it is today, though the parts it asks about are now partly settled, or cut to "What makes a declaration valid?", leaving its 'are open' sentences to say what is still undecided. No question is removed, so the handbook's count of 30 stands. LoudFailure and the @guidance sentence are untouched; they are set c's."
    - **Answer:** "Carry, opening narrowed". Its description: "Carries the same text, with open question 20 opening "What makes a declaration valid?"; its 'are open' sentences say what is undecided." Its preview:

      ```text
      value TableDefinition and rule DeclareTable: as in the first
      option.

      open question "20. What makes a declaration valid? Settled: one
      rule says which characters a name may hold and whether its case
      is folded, for table, namespace and column names alike: a name
      may hold only ASCII letters, digits and underscores, and any
      further detail of that grammar, and whether case is folded, are
      open. The order of a key's columns does not matter. A
      declaration is refused, when it is made, if a name in it holds
      any other character, is longer than a limit, or is a reserved
      word; if it lists two columns of one name; if its key holds a
      column that is not integer or text, or an optional column, names
      a column it does not declare, or names one column twice; if it
      declares a keyed state table with an empty key; or if a column
      has the name of a field the client adds to each row it hands
      over. The limit and its unit, which words are reserved, and
      which names the client's fields have, which follows the
      hand-over's form (open question 15), are open. The rules do not
      model these refusals: until decided, the only declarations
      refused are one that omits the tenant scope and one that
      conflicts with an earlier declaration."
      ```

    - The other options were "Carry, opening kept" and "Not as shown".

The question's words "and so does what answer 3 didn't touch" were a slip: answer 3 was about `just install-tools` and bears on nothing in the specification. The preview of the option chosen names the first option's edits to `TableDefinition` and `DeclareTable`; their text is in the first option's preview:

```text
value TableDefinition, comment and field:
-- What a declaration states, and what a hand-over repeats for
-- each table. Columns are a set: two declarations that list the
-- same columns in a different order are identical. The key is the
-- set of key column names of a keyed state table, and is empty for
-- every other kind: two declarations that list the same key
-- columns in a different order are identical. The tenant scope is
-- absent only in a declaration that omits it, which is refused.
    key: Set<String>

rule DeclareTable, comment, sentence added at its end:
-- ... both fail loudly and change nothing. Open question 20
-- settles further causes of refusal, which these rules do not
-- model.
```

#### Sets b and c: one namespace per table, and a declaration refused during a run (tickets 21 and 23), 2026-12-04

Before set c was put, `docs/project/open-decisions.md` was read. Its Product entry "How the client reports its own failures to the host application" is near set c; no option put closes it, since the specification stays a proposal and only a decision record closes an entry, and each question on set c said so.

Dialog 1, three questions. Set b's first question and set c's were put together, as neither depends on the other.

22. **Open question 10, one namespace per table.** "Set b, open question 10: does every table belong to exactly one namespace? (A default namespace is put next, as it depends on this.) Today every declaration names one, and a table is known by its namespace and name. Research 21: every table in exactly one, with a named default (PostgreSQL public, DuckDB main, SQLite main, ClickHouse default, Paimon default); exactly one, which must be named (BigQuery's dataset; OpenTelemetry's meter, required, though an empty one is tolerated, otel-16); optional, left empty or absent when none is given (Avro, Protocol Buffers pb-6, Iceberg ice-9); none (Prometheus, where a namespace is a prefix joined into the name; Delta's protocol). Levels vary: one, two, any number, or one flat dotted string. Stated reasons are for HAVING namespaces: separate parties use one name without colliding (OpenTelemetry: a meter lets a library "register a metric using any name, such as latency, without worrying about collisions", otel-18; PostgreSQL pg-19, pg-14; Protocol Buffers pb-6, pb-7), and logical groups easier to manage (pg-20). Each fits only if several libraries declare tables through one client, which the specification doesn't say, or tables from different applications meet in one collector or store, which is outside it (Inferred). Your leaning, as a leaning (CONTEXT.md:89): "Currently, name only. Leave an open question to explore further along the proposed dimension as well as others." Open question 9 (what a namespace promises) was not researched and is not put. No comparable justifies."
    - **Answer:** "Exactly one". Its description: "Informs: PostgreSQL, DuckDB, SQLite, ClickHouse, Paimon, BigQuery, OpenTelemetry's meter. Matches today's rules. Cost: every declaration carries a namespace, unless a default (next) supplies one." Its preview:

      ```text
      open question "10. Is there a default namespace? Settled: every
      table belongs to exactly one namespace. Until decided, every
      declaration names one, and a table is known by its namespace and
      name."

      and in the comment above rule DeclareTable:

      -- A table may be declared at any time, with or without a run in
      -- force. Within a confluence a table is known by its namespace and
      -- name. A declaration that omits ...
      ```

    - The other options were "Optional", "None" and "Leave it open".
23. **Set c, the `@guidance` sentence and `LoudFailure`.** "Set c, a declaration refused during a run: what becomes of the @guidance sentence "Declaring fails loudly because it runs at start-up, where the developer can see it", and of LoudFailure for such a declaration? Research 23's verdict: the loud refusal of a declaration made while a run is in force "rests on no stated why". The sentence's reason is client_golang's for a conflicting redeclaration (A1.7) and doesn't hold by its own terms for a declaration that isn't part of the host's start-up; an omitted tenant scope rests on none. The verdict "does not say the behaviour is wrong, and it does not favour a quiet refusal": reasons against loud after start-up don't transfer whole either (OpenTelemetry's principles hold for Python's exception, not Rust's error result; others rest on third-party libraries or on a quiet path nobody has defined). No report was found of a catchable exception or a returned error, refused after start-up, that ended a host. The verdict covers only today's two causes; set a added many (characters, length, reserved words, two columns of one name, key types, optional, undeclared, repeated or empty keys, collisions), and research 23 says it "would need taking again". The failure posture was delegated: you didn't pick it (CONTEXT.md:92, "Where a choice was delegated"). No preview holds a quiet refusal, which the specification doesn't define (L7); if you want one, say so in a note and I'll ask which parts you decide and record them in a new open question. That framing is the ticket author's, not the research's. Whatever you choose stays a proposal: the register entry on how the client reports its own failures stays open."
    - **Answer:** "Record an open question". Its description: "Keeps the loud refusal until decided, and adds open question 36; the count of open questions becomes 31." Its preview:

      ```text
      surface Declaring, @guidance:

      -- Declaring fails loudly. At start-up the developer can see the
      -- failure; whether a declaration refused while a run is in force
      -- should fail loudly too is open question 36. Whether a
      -- declaration should carry a version or a definition hash is open
      -- question 13. Columns are known by their names, and carry no ids.

      open question "36. Should a declaration refused while a run is
      in force fail loudly, as one refused at start-up does? The
      research in
      .scratch/client-spec/research/23-a-declaration-refused-during-a-run.md
      informs this: it found no stated reason that transfers for a loud
      refusal at that time, and none against one that transfers whole.
      Until decided, every refused declaration fails loudly, whenever
      it is made."

      LoudFailure: unchanged.
      ```

    - The other options were "Loud; reword sentence" and "Leave as it is".
24. **Set c, who declares tables.** "Set c, who declares tables: will third-party libraries declare tables, or only the host application's own code? Research 23: "Whether third-party libraries will declare tables is not recorded anywhere in the specification or CONTEXT.md." The specification names a developer declaring "at global scope". Many of the quiet comparables' reasons rest on libraries the developer doesn't control: OpenTelemetry (libraries register without coordinating, B1.9; registration isn't part of initialisation because libraries loaded later register more, B1.43), Micrometer (third-party code registers meters, B3.9, B3.14; "better to lose some observability info than cause issues for the application", B3.10). The same premise bears on namespaces (otel-18). Where the answer is recorded is put next, and if recording it would decide the product's design I'll stop and ask."
    - **Answer:** "Libraries will". Its description: "Third-party libraries are expected to declare tables. Then the quiet comparables' premise (L2) holds here, and set c may be worth taking again." Its preview:

      ```text
      The sentence to record (where, asked next):

      Third-party libraries, as well as the host application's own
      code, are expected to declare tables.
      ```

    - The other options were "Only the application" and "Not known yet".

Dialog 2, three questions, each depending on an answer in dialog 1.

25. **Open question 10, a default namespace.** "Set b, open question 10, second part: is there a default namespace? You settled that every table belongs to exactly one namespace, and that third-party libraries will declare tables. Research 21: a named default when none is given in PostgreSQL (public), DuckDB and SQLite (main), ClickHouse and Paimon (default). PostgreSQL's stated reason, for a default found on a search path: "Qualified names are tedious to write, and it's often best not to wire a particular schema name into applications anyway" (pg-17). The cost it names: "The ability to create like-named objects in different schemas complicates writing a query that references precisely the same objects every time. It also opens up the potential for users to change the behavior of other users' queries, maliciously or accidentally" (pg-18). No default, the namespace must be named: BigQuery's dataset (unless a query request names a default, bq-7), OpenTelemetry's meter (required; an empty name gets no default, otel-16). These reasons concern SQL text that many users write against one server; they fit here only through several parties declaring through one client or tables meeting downstream (Inferred). Your answer that libraries will declare tables bears on that premise. Two libraries that both took a default would share one namespace (the agent's reading). Not known: how a default would appear in the hand-over or downstream. No comparable justifies."
    - **Answer:** "No default". Its description: "Informs: BigQuery (bq-7), OpenTelemetry's meter (otel-16). Cost: every declaration must name its namespace. Decides open question 10 whole, so it is removed (open question 36 is added in set c, so the count stays 30)." Its preview:

      ```text
      open question 10: removed.

      Comment above rule DeclareTable:

      -- A table may be declared at any time, with or without a run in
      -- force. Every table belongs to exactly one namespace, which its
      -- declaration names, and within a confluence a table is known by
      -- its namespace and name. A declaration that omits the tenant
      -- scope ...
      ```

    - The other options were "A named default" and "Leave it open".
26. **Set c, where the answer on who declares is recorded.** "Set c: where is your answer that third-party libraries will declare tables recorded? The specification is a proposal, so recording it there decides nothing outside it: the register is unchanged. Today the comment over surface Declaring reads "The developer, at global scope." CONTEXT.md holds leanings and context for the tickets; a ticket edits it only as you choose, in a commit of its own."
    - **Answer:** "Both". Its description: "In the specification's comment and in CONTEXT.md, as in the two previews before this one."
    - The two previews this description points to were those of the question's first two options, "Specification" and "CONTEXT.md". The agent's record of this question did not keep them, against the rule that each answer is recorded with the text of the preview chosen. What the answer left is: in `docs/specs/transect-client.allium`, the comment above `surface Declaring`, "The developer, at global scope. Third-party libraries, as well as the host application's own code, are expected to declare tables."; and in `.scratch/client-spec/CONTEXT.md`, under "Leanings, not decisions", "**Who declares tables.** On 2026-12-04 the maintainer answered (ticket 26) that third-party libraries, as well as the host application's own code, are expected to declare tables." These are the texts carried, not the previews.
    - **Note:** "I'd also like you to create a ticket to consider what this would look like internally, how we model it, as well as what the interface would look like (e.g. sketch out a prototype of what this would look like in practice). /to-tickets"
    - The other options were "Specification", "CONTEXT.md" and "Hand-back only".
27. **Set c, a note in open question 36.** "Set c: should open question 36 note that libraries will declare tables? Research 23 set aside several quiet comparables' reasons because they rest on libraries the developer doesn't control (its L2: OpenTelemetry B1.9, B1.28, B1.43; Micrometer B3.9, B3.10, B3.14). Your answer makes that premise hold here. Whether those reasons then fit is a fit judgement no one has made: research 23 didn't weigh them under this premise, so the note would say they may bear, not that they do."
    - **Answer:** "Add the note". Its description: "Open question 36 gains one sentence; nothing is judged." Its preview:

      ```text
      open question "36. Should a declaration refused while a run is
      in force fail loudly, as one refused at start-up does? The
      research in
      .scratch/client-spec/research/23-a-declaration-refused-during-a-run.md
      informs this: it found no stated reason that transfers for a loud
      refusal at that time, and none against one that transfers whole.
      Third-party libraries are expected to declare tables, so the
      reasons it set aside for resting on them may bear on this. Until
      decided, every refused declaration fails loudly, whenever it is
      made."
      ```

    - The other option was "No note".

#### Set d: one client handle from several threads or tasks (ticket 22), 2026-12-04

Dialog 1, one question. Its previews showed open question 27 whole, with the two stale sentences untouched.

28. **Open question 27, which candidate.** "Set d, open question 27: may one client handle be used from several threads or tasks at once? Today's interim (SharedHandle): yes. Research 22 weighs three candidates, every fit "informs". SHARED. Threads: comparables meant to be shared (metrics Counter, tracing Span, reqwest Client, sqlx Pool, log's global logger, CPython Logger, OpenTelemetry's API, Go context), with stated reasons such as one request span written from two threads, and concurrent safety as "table stakes" (C1). Async: Rust's tokio::spawn needs Send + 'static, so a handle reaches a spawned task only as an owned or shared value (A4); Python tasks share one thread (B6). Tenant: every thread or task writing through one handle writes under its tenant unless a write names its own. Outlives the block: such a write is discarded and counted, as today. Cost: how a handle's own state is kept safe bears on "never blocks" (only an atomic add is read as not waiting, and not on every target; locks can wait); a write on one thread can race a close on another, which the rules don't order. ONE AT A TIME. Comparables: sqlx's connection (&mut self, may pass between tasks), sqlite3 (refuses another thread at run time), tracing's and OpenTelemetry Rust's !Send guards, Trio; reasons: wrapper state and compatibility (sqlite3), a Mutex bottleneck (sqlx), a per-thread value restored on drop (guards). Async: tokio task-locals, asyncio's per-task context copy, Sentry's forked scopes. Cost: only Rust can enforce it with no run-time outcome; a Python run-time refusal that raises would contradict NeverFailsNeverBlocks as written; Python could only document it or use a check that can't raise, which no comparable surveyed does. SPLIT. Either client could be the one that refuses; OpenTelemetry's Technical Committee member suggested an optional non-safe API beside a safe default, a Rust-specific concern (C1), adopted by no one. No primary source states what Rust or Python users in general expect. How PyO3 lets a class be shared between Python threads "was not surveyed". No comparable justifies. Whether your choice counts as one behaviour, and what it leaves unsettled, come in later dialogs."
    - **Answer:** "Leave it open". Its description: "Nothing is decided; the interim stays." Its preview:

      ```text
      open question "27. May one client handle be used from several
      threads or tasks at once? Before deciding, search prior art, and
      weigh what users of the Rust client and users of the Python
      client would each expect. The research in
      .scratch/client-spec/research/16-client-shape-and-failure-posture.md
      informs this; it covers neither asyncio tasks nor that
      comparison. Until decided, a handle may be used from several
      threads or tasks at once."

      (unchanged here; the two stale sentences are put in a later
      dialog)
      ```

    - **Note:** "i'm leaning this way because of the context management functionality. So you set the tenant key, for instance, and then all rights therein are associated with that tenant. That gets pretty complicated unless you're, you know, the consumer is using very strict structured concurrency. And that's not something that we can assume. For Python, it would be worth it to look at Sentry a bit more deeply, as well as structlog.  For Rust, for the Rust client, the answer may be different. I'm not sure.  It's possible that different languages may behave differently here."
    - The other options were "Shared", "One at a time" and "Split".

No candidate was chosen, so the questions on whether it counts as one behaviour and on what it leaves unsettled were not put. The maintainer's note was taken as a request for more research and put back as such.

Dialog 2, three questions.

29. **Set d, a follow-up research ticket.** "Set d: your note on open question 27 says it would be worth looking more deeply at Sentry and at structlog for Python, that Rust's answer may differ, and that the languages may behave differently. The ticket's procedure for a request for more research is to write a follow-up research ticket on this branch and leave the question and its interim as they are. Research 22 already covered Sentry's SDK specification (C7: scopes forked per request, job or task; RFC 0122) but not the Python SDK's code, nor structlog. It did not survey how PyO3 lets a class be shared between Python threads. Is a research ticket what you want?"
    - **Answer:** "Write the ticket". Its description: "A research ticket (findings only) on how Sentry's Python SDK and structlog carry context, such as a tenant, across threads and asyncio tasks, and why, with how Rust comparables differ and how PyO3 shares a class between threads. Open question 27 stays as it is." Its preview:

      ```text
      # 33: Research how context bound to a handle travels across threads and tasks

      **Status:** ready-for-agent
      **Blocked by:** None (can start immediately).
      **External precondition:** Web research must be authorised.

      What to build: findings on how Sentry's Python SDK (its code, not
      only its specification) and structlog bind context such as a
      tenant and carry it across threads and asyncio tasks, with their
      stated why; how the Rust comparables research 22 read differ; and
      how PyO3 lets a class be shared between Python threads, on the
      default and free-threaded builds. It bears on open question 27
      and recommends no answer. Your note on it is quoted in full.
      ```

    - The other option was "No ticket".
30. **Set d, the maintainer's leaning in open question 27.** "Set d: should open question 27 record your note as your leaning, as open question 35 records one? Your words: "i'm leaning this way because of the context management functionality. So you set the tenant key, for instance, and then all rights therein are associated with that tenant. That gets pretty complicated unless you're, you know, the consumer is using very strict structured concurrency. And that's not something that we can assume. ... For Rust, for the Rust client, the answer may be different. I'm not sure. It's possible that different languages may behave differently here." I read "rights" as "writes": is that right? The previews show only the sentence added; open question 27 is shown whole before it is carried."
    - **Answer:** "In your words". Its description: "A short paraphrase, marked as your leaning; "rights" read as "writes"." Its preview:

      ```text
      ... The maintainer's leaning: sharing a handle makes the context
      it carries, such as its tenant, hard to reason about unless the
      consumer uses strict structured concurrency, which cannot be
      assumed; and the answer may differ between the Rust client and
      the Python client. Until decided, a handle may be used from
      several threads or tasks at once."
      ```

    - The other options were "Quoted verbatim" and "Hand-back only".
31. **Set d, the two stale sentences.** "Set d: what becomes of open question 27's two stale sentences? It says "Before deciding, search prior art, and weigh what users of the Rust client and users of the Python client would each expect" and that research 16 "covers neither asyncio tasks nor that comparison". Research 22 has since searched prior art, covered asyncio tasks, and made the comparison, and found that no primary source states what Rust or Python users in general expect. This is your choice, as the premise of open question 17 was in ticket 20's question 12. The previews show only this sentence; the whole question is shown before it is carried."
    - **Answer:** "Point to research 22". Its description: "Both stale sentences go; the question cites research 16 and 22 and says what 22 found about users' expectations." Its preview:

      ```text
      open question "27. May one client handle be used from several
      threads or tasks at once? The research in
      .scratch/client-spec/research/16-client-shape-and-failure-posture.md
      and
      .scratch/client-spec/research/22-a-client-handle-shared-between-threads-or-tasks.md
      informs this; no primary source it found states what Rust or
      Python users in general expect. ... Until decided, a handle may
      be used from several threads or tasks at once."
      ```

    - The other option was "Keep them".

The maintainer then asked, in a message: "Can we look at that question again, but can you provide more context? And /show-me what exactly are we talking about." `/show-me` is not a skill available in this session, so a page was made instead: "Sharing a client handle", a private artifact, https://claude.ai/artifact/PScyS5AsSKV89gJMrQP4EK. It shows one block's timeline with a thread, an async task and a task that outlives the block writing through one handle; ambient context beside the explicit handle the specification describes; each candidate; why Rust and Python differ; and the costs. It recommends none. Its source is not tracked.

Dialog 3, two questions.

32. **Open question 27, put again with more context.** "Open question 27, put again with more context, as you asked. The page https://claude.ai/artifact/PScyS5AsSKV89gJMrQP4EK shows one request's block with a thread, an async task and a task that outlives the block, all writing through one handle. It sets your note's concern beside what the specification says, and shows each candidate, why Rust and Python differ, and what each costs. The key point: as specified, the tenant is not ambient. It lives on the handle object and every write names its handle, so a thread or task writes under a tenant only if it was given that handle (research 22's reading of the rules). A task that outlives the block can't misattribute a row; its writes are discarded and counted. What sharing adds is one handle's open-or-closed status reached from several threads, and a write that races the close. Candidates, as before: SHARED (today's interim; costs: keeping that status safe without blocking, and the unordered race). ONE AT A TIME (Rust refuses at compile time; Python can only document it or use a check that can't raise). SPLIT (either client could be the one that refuses). Every fit "informs"; no comparable justifies; no source states what users in general expect; PyO3 wasn't surveyed. Each preview shows open question 27 as your answers 30 and 31 left it. If your answer here changes, answers 29 to 31 are put again."
    - **Answer:** "One at a time". Its description: "Informs: sqlx, sqlite3, the !Send guards, Trio. Cost: only Rust enforces it; Python documents it or checks without raising; whether a handle may pass between threads stays open." Its preview:

      ```text
      open question "27. May one client handle be used from several
      threads or tasks at once? The research in
      .scratch/client-spec/research/16-client-shape-and-failure-posture.md
      and
      .scratch/client-spec/research/22-a-client-handle-shared-between-threads-or-tasks.md
      informs this; no primary source it found states what Rust or
      Python users in general expect. Settled: a handle is used by one
      thread or task at a time. SharedHandle does not state it yet:
      until decided, a handle may be used from several threads or
      tasks at once."

      (What it leaves open, and whether your leaning stays, is put
      next.)
      ```

    - **Note:** "For python, if attempting to write to a closed client handle, it should raise, imo."
    - The other options were "Shared", "Split" and "Leave it open".
33. **Set d, whether the tenant is ambient.** "Is the tenant meant to be ambient? Your note describes a tenant set for everything inside a block. As specified, it lives on the handle and every write names its handle; nothing is inherited by threads or tasks. An ambient tenant, as in Sentry's scopes or structlog's contextvars, would let code inside the block write under it without being handed the handle. That is a different design, and the specification doesn't propose it. Research 22: asyncio copies context into a new task (B3); whether a new thread inherits it depends on the build and a flag (B4); Sentry moved to scopes forked per request, job or task so that async code is isolated (C7). No comparable justifies."
    - **Answer:** "Explicit, as specified". Its description: "The tenant stays on the handle; nothing changes in the specification." Its preview:

      ```text
      (no change)
      ```

    - The other options were "Open question on ambient", "Into ticket 33" and "Leave it open".

Answer 32 chose a candidate, so what it leaves unsettled was put next, in research 22's words, with the maintainer's note on a closed handle put as a question of its own, since it reaches beyond open question 27.

Dialog 4, three questions.

34. **Open question 27, whether a handle may pass between threads or tasks.** "Open question 27, one at a time: may a handle pass from one thread or task to another, so long as only one uses it at a time? Research 22: "whether it may pass from one to another is not settled by the candidate". sqlx's connection may: it takes &mut self, so one task at a time, and is Send, so it may move between tasks (A7, Inferred). sqlite3's may not: it refuses, at run time and by default, a connection used from a thread other than the one that created it (B5; reasons: older SQLite versions, then the wrapper object's own state and compatibility). tracing's and OpenTelemetry Rust's guards are !Send, because each restores a per-thread value when dropped (A2, A5), which the explicit handle doesn't do. Note: binding to one thread doesn't stop several tasks on that thread reaching the value (A4, C4, Inferred). No comparable justifies."
    - **Answer:** "Stays where opened". Its description: "Informs: sqlite3 (B5), the !Send guards (A2, A5). Cost: a handle can't be handed to a worker thread at all; on one thread, several tasks may still reach it." Its preview:

      ```text
      open question "27. ... Settled: a handle is used only by the
      thread or task that opened it. ..."

      (The whole question is shown for confirmation before it is
      carried.)
      ```

    - The other options were "May pass" and "Leave it open".
35. **Open question 27, how the Python client holds the rule.** "Open question 27, one at a time, the Python client: how is the rule held? Research 22: in Python "the refusal could be documentation alone, or a run-time check that, to keep the promise, could not raise, such as a discard and a count like a write through a closed handle; no comparable surveyed does the latter". sqlite3 raises when a connection is used from another thread (B5). A raise contradicts NeverFailsNeverBlocks as written (opening, closing and writing never fail). Rust can refuse at compile time, with no run-time outcome; how the Rust client holds it stays open whatever you choose here. Your note on the next question, that a write through a closed handle should raise in Python, may bear on this too."
    - **Answer:** "Documentation only". Its description: "Python documents the rule and checks nothing. Cost: a breach goes unseen, and what it does is undefined." Its preview:

      ```text
      open question "27. ... In the Python client the rule is stated
      in documentation and not checked. ..."
      ```

    - The other options were "Check; discard and count", "Check that raises" and "Leave it open".
    - **Correction (adversarial review, round 1):** the cost "what it does is undefined" is not from research 22, which says only that the refusal "could be documentation alone" and that how PyO3 lets a class be shared between Python threads "was not surveyed". What a PyO3 class does when used from a second thread is what ticket 33 researches. The question was put again as question 66.
36. **A write through a closed handle in Python.** "Your note: "For python, if attempting to write to a closed client handle, it should raise, imo." Today such a write, in both clients, is discarded and counted (DiscardWriteThroughClosedHandle, counter discarded_client_closed), and NeverFailsNeverBlocks says "Opening a handle, closing one and writing never fail and never block", a promise you confirmed. This is part of the failure posture you delegated (CONTEXT.md:92); a change here stays a proposal and leaves the register entry on how the client reports its own failures open. Research 22: Trio and asyncio.TaskGroup raise RuntimeError on a closed nursery or a finished group (C4, B6); OpenTelemetry's implementations SHOULD ignore calls on an ended span, no reason found (C1); a Rust closure scope can refuse a use after the block at compile time, which Python can't (C3, B2). A raise in Python only would differ from Rust, against one behaviour for both. No comparable justifies. This is outside open question 27, so no option changes it silently."
    - **Answer:** "Settle: Python raises". Its description: "Settles the raise in Python as a decision the rules don't model yet; which exception, whether the write is still counted, and what Rust does stay open. NeverFailsNeverBlocks points to it." Its preview:

      ```text
      @guarantee NeverFailsNeverBlocks
          -- Opening a handle, closing one and writing never fail and
          -- never block, whatever the state of the confluence, the run,
          -- the queue or the data writer. A write returns nothing. The
          -- one exception is settled in open question 37.

      open question "37. How does the Python client raise for a write
      through a handle whose block has ended, is that write still
      counted, and what does the Rust client do? Settled: in the Python
      client such a write raises. The maintainer's view: 'For python,
      if attempting to write to a closed client handle, it should
      raise, imo.' The rules do not model the raise: until decided,
      such a write is discarded and counted in both clients."
      ```

    - The other options were "Open question" and "Hand-back only".

Dialog 5, four questions: whether the candidate counts as one behaviour, and answers 29 and 30 put again now that a candidate was chosen. Answer 31, on the stale sentences, stands.

37. **Open question 27, one behaviour.** "Open question 27: does what you chose count as one behaviour for Rust and Python, under your standing guidance ("One behaviour for Rust and Python")? What you chose: a handle is used only by the thread or task that opened it; Python states that in documentation and doesn't check it; how Rust holds a caller to it is open (research 22: Rust can refuse at compile time, with no run-time outcome). Research 22: "'One at a time' can be stated the same in both, but only Rust can enforce it with no run-time outcome ... Whether either counts as one behaviour under the standing guidance is the maintainer's to say." Separately, your answer 36 settles that a write through a closed handle raises in Python, while Rust is open there."
    - **Answer:** "One behaviour". Its description: "The rule is one; the clients differ only in how a caller is held to it." Its preview:

      ```text
      In open question 27, after its Settled part:

      The maintainer counts this as one behaviour for both clients: they
      differ only in how a caller is held to it.
      ```

    - The other options were "A stated difference" and "Leave it open".
38. **Ticket 33, put again.** "Ticket 33 (answer 29) was planned when open question 27 was left open: research on how Sentry's Python SDK and structlog carry context across threads and tasks, how the Rust comparables differ, and how PyO3 shares a class between Python threads. You have now chosen a candidate and kept the tenant explicit. What becomes of ticket 33?"
    - **Answer:** "Narrow it". Its description: "Research only what is still open: how the Rust client could hold a caller to one thread or task (Send/Sync, scopes), and how PyO3 exposes a class that must stay on one thread, on the default and free-threaded builds; plus how a Python write through a closed handle could raise (open question 37)." Its preview:

      ```text
      # 33: Research how each client could hold a handle to the thread
      # or task that opened it

      What to build: findings on how a Rust type can be kept to one
      thread or task (Send, Sync, scopes) and why comparables chose
      so; how PyO3 exposes a class that must stay on one thread, on the
      default and free-threaded builds (its unsendable classes, if any);
      and how comparables raise for use after close in Python. It bears
      on open questions 27 and 37 and recommends no answer.
      ```

    - The other options were "Write it as planned" and "No ticket".
39. **The leaning in open question 27, put again.** "Your leaning in open question 27 (answer 30) was recorded when you left it open: sharing a handle makes its context hard to reason about without strict structured concurrency, and the answer may differ between the clients. You have now decided the candidate. Does the leaning stay in open question 27?"
    - **Answer:** "Drop it". Its description: "The decision replaces it; the leaning stays in the hand-back as answer 30." Its preview:

      ```text
      (no leaning sentence in open question 27)
      ```

    - The other option was "Keep it".
40. **Where the decision on open question 27 is stated.** "Where is the decision stated? Your answer 32's preview kept SharedHandle as the interim ("SharedHandle does not state it yet: until decided, a handle may be used from several threads or tasks at once"). With answers 34 and 35, what is settled is now concrete enough to state in the guarantee itself, leaving only Rust's way open."
    - **Answer:** "Restate the guarantee". Its description: "SharedHandle is replaced by a guarantee stating the settled rule; open question 27 keeps only how Rust holds it." Its preview:

      ```text
      @guarantee OneThreadOrTaskPerHandle
          -- A handle is used only by the thread or task that opened it
          -- (settled in open question 27). The Python client states this
          -- in documentation and does not check it; how the Rust client
          -- holds a caller to it is open question 27.

      open question "27. How does the Rust client hold a caller to
      using a handle only on the thread or task that opened it? ...
      Until decided, the Rust client states it as the Python client
      does."
      ```

    - The other option was "As answer 32 showed".

Dialog 6, one question: the whole of set d, put for confirmation before it was carried.

41. **Set d, confirmed before it was carried.** "Set d, confirm before it is carried. The preview shows every edit set d makes, composed from answers 31 and 32 and 34 to 40. The joining words are mine. Open question 37 is added, so the handbook's count of open questions (docs/how-to/work-with-the-specs.md) goes from 30 to 31 in the same commit. DiscardWriteThroughClosedHandle and the write rules are unchanged: the raise is settled but not modelled, as answer 36's preview said."
    - **Answer:** "Carry as shown". Its description: "Carries the text in the preview." Its preview:

      ```text
      surface Writing:

          @guarantee NeverFailsNeverBlocks
              -- Opening a handle, closing one and writing never fail and
              -- never block, whatever the state of the confluence, the run,
              -- the queue or the data writer. A write returns nothing. The
              -- one exception is settled in open question 37.

          @guarantee OneThreadOrTaskPerHandle      (replaces SharedHandle)
              -- A handle is used only by the thread or task that opened it
              -- (settled in open question 27). The Python client states this
              -- in documentation and does not check it; how the Rust client
              -- holds a caller to it is open question 27.

      open question "27. How does the Rust client hold a caller to using
      a handle only on the thread or task that opened it? The research
      in .scratch/client-spec/research/16-client-shape-and-failure-posture.md
      and .scratch/client-spec/research/22-a-client-handle-shared-between-threads-or-tasks.md
      informs this; no primary source it found states what Rust or
      Python users in general expect. Settled: a handle is used only by
      the thread or task that opened it, and the Python client states
      this in documentation and does not check it. The maintainer counts
      this as one behaviour for both clients: they differ only in how a
      caller is held to it. Until decided, the Rust client states it as
      the Python client does."

      open question "37. How does the Python client raise for a write
      through a handle whose block has ended, is that write still
      counted, and what does the Rust client do? Settled: in the Python
      client such a write raises. The maintainer's view: 'For python, if
      attempting to write to a closed client handle, it should raise,
      imo.' The rules do not model the raise: until decided, such a
      write is discarded and counted in both clients."

      work-with-the-specs.md: "The module carries 31 open questions"
      ```

    - The other option was "Not as shown".

#### Set e: names for core and confluence (ticket 24), 2026-12-04

Before any name was put, the shortlist rule was shown on a page, "Name shortlist rule", a private artifact, https://claude.ai/artifact/VsknW1ehjiUDU3sjkxsYzh, with every cell of research 24's tables as read and what each test removed; its source is not tracked. The rule's questions are about how names are shown, not about the specification, so they had no previews. Three were multi-select, and a ticked option stands. Only question 42 said that an unticked one does not; questions 43 and 44 said only "Tick each that stands".

Dialog 1, four questions.

42. **The shortlist rule's three tests.** "Set e, open question 18: which of the shortlist rule's three tests stand? The page https://claude.ai/artifact/VsknW1ehjiUDU3sjkxsYzh shows the rule, every cell of research 24's tables as read, and what each test removes. The three tests are from the plan you approved for ticket 26, which is not tracked in this repository, so a reader can't check them. 1 Kind: a name is kept if a comparable using it holds all three parts of research 24's kind test (core: 27 names to 19; confluence: 11 to 8). 2 Reason: removes nothing; each option says whether a reason for the word was found. 3 Clash: removes a name research 24 lists as already a term here (core: 19 to 14; confluence: 8 to 5). Tick each test that stands; an unticked test does not stand. 'Leave it open' answers none, and then no name is put for either word: open question 18 keeps what it says of core, and confluence's last question holds only the two ways of keeping it."
    - **Answer:** "3 Clash, 2 Reason, 1 Kind"
    - The options were "1 Kind", "2 Reason", "3 Clash" and "Leave it open".
43. **The author's readings 1 to 3.** "Set e: which of the author's first three readings of the rule stand? Each is the ticket author's, not the plan's. R1: a compound is split into section C's entries (MeterRegistry is meter and registry, each tested alone). R2: test 1 is passed by a comparable, and so by every name in its row. R3: for core, test 1 is read from table A's cells; a part fails where the cell says "Fails", "In part" or "Not shown", or holds only through another, installed object; it holds where the cell says replaceable. Four cells fit no wording and keep their names, quoted on the page: A10 "Replaceable; scoped in the test form", A13 "Replaceable; the test form is scoped" (both read as replaceable), A14 "Replaced for the test run, and per test", A19 "Added and removed". Tick each that stands. 'Leave it open' answers none: no name is put for core while R3 is unanswered, and none for either word while R1 or R2 is."
    - **Answer:** "just figure it out. Try to do a good job. Ask Neon (`agy`) for help"
    - The options were "R1 Split compounds", "R2 Row passes", "R3 Read the cells" and "Leave it open".
44. **The author's readings 4 and 5.** "Set e: which of the author's last two readings stand? R4: test 3 keeps a name that only occurs in passing in this repository (dispatch, exporter, provider, transport, backend, sdk, processor survive this way; for sdk, the glossary says the client is not called "SDK", glossary.md:18). R5: each shortlist question before the last takes any number of picks (the last takes one; core's last holds at most three names, confluence's at most two). Tick each that stands. 'Leave it open' answers neither, and no name is put for either word."
    - **Answer:** "R5 Many picks"
    - The options were "R4 Passing mention", "R5 Many picks" and "Leave it open".
45. **A name of a part below, or one word of a compound.** "Set e: does a name pass test 1 when it names a part below what is installed, or is one word of a compound? Research 24 says which object each part holds for where "a comparable's installed object and its backend are different things". Marked on the page: transport (a part below the client, A5, A12); exporter (the component itself at A3, a part below at A4); provider, sdk and meter (words of TracerProvider, SdkTracerProvider, MeterProvider, MeterRegistry) for core; provider, meter (also the Meter below the provider) and proxy (DatabaseProxy) for confluence. If they don't pass, core's survivors are subscriber, dispatch, dispatcher, recorder, exporter, hub, reporter, logger factory, processor and backend, and confluence's are blueprint and router. This is about how names are shown, not the specification."
    - **Answer:** "just figure it out. Try to do a good job. Ask Neon (`agy`) for help"
    - The options were "They pass", "They don't pass" and "Leave it open".

Answer 44 ticked R5 alone, and the agent took that to mean R4 does not stand, an inference put back to the maintainer as question 56 below: test 3 also removes a name that only occurs in passing in this repository. Answers 43 and 45 left readings R1 to R3, and whether a name of a part below or one word of a compound passes, to the agent, with Neon's help. Neon (`agy`, `gemini-4-neon-high`, conversation `e35c9663-feee-46b2-ac77-d6dd40d12539`) was given research 24, the shortlist page and a neutral prompt, and asked for advice only. It ran in `agy`'s default mode, from a scratch directory outside the worktree, with writes denied in `--settings` and its permission prompts not skipped. The copies' hashes were unchanged afterwards. The run's check of `git status` differed only because the agent committed the hand-back while Neon ran. Neon advised:

- R1: keep a compound's head noun (provider in `MeterProvider`, registry in `MeterRegistry`, proxy in `DatabaseProxy`) and drop its modifiers (meter, sdk), as section C's introduction already drops qualifiers such as `Tracer` and "wrapped".
- R2: apply test 1 to each named component, not to a whole row, since rows mix layers (A4, A5, A12, A13, A20, B5, B6).
- R3: let it stand, reading part 2 as "at least replaceable"; all four cells that fit no wording (A10, A13, A14, A19) hold.
- A name of a part below what is installed fails (transport, exporter at A4, `Meter` below a provider); for a compound, the head noun passes and modifiers fail.

It also found that the shortlist page left proxy out of its list of names that only occur in passing (C25: rustup's proxy for cargo).

The agent's decision, with Neon's advice:

- R1 as Neon advised: head nouns only.
- R2 does not stand: test 1 is applied per named component.
- R3 stands, and A10, A13, A14 and A19 hold part 2.
- A name of a part below what is installed fails, except where the part below is only the test form, the shape research 24 says is "not a failure of the test". So hub passes (A5: the `Hub` is installed, with a test transport below), and dispatcher passes too, against Neon's list, by the same shape (A2: a `Dispatch` is what `set_default` installs, with test subscribers inside it). A modifier in a compound fails; a head noun passes.
- For confluence, meter passes, against Neon's list: research 24's B6 names `Meter` and `get_meter` beside the provider, and a `Meter` is the object instruments are declared against, which holds all three parts on its own (B5, B6). Neon marked both dispatcher and meter as where it was unsure.

What each test removed, with these readings:

- **Core, test 1.** Removed: logger (A1, A8), allocator (A6), sink (A7), drain (A8), metric reader (A11), binding (A16), core and facility (A17), appender (A20, A21), and, as modifiers or parts below, sdk and meter (A4, A11, A19), transport (A5, A12) and exporter at A4; provider fails at A11, A15, A16 and A20, and as the head of `TracerProvider` passes at A4 only. logger factory fails per component: A13's test forms are loggers, not factories. Passing: subscriber, dispatch, dispatcher, collector (A2); recorder, exporter (A3); provider (A4); hub (A5); reporter (A9); handler (A10); client (A12); logger, processor (A13); backend (A14); registry (A19).
- **Core, test 3.** Removed as terms here: collector, client, logger, handler, registry. Removed as only in passing: dispatch, exporter, provider, processor, backend. Standing: subscriber, dispatcher, recorder, hub and reporter.
- **Confluence, test 1.** Passing: provider, as the head of `MeterProvider`, and meter, as the `Meter` (B5, B6); database, proxy (B10); database (B11); app (B13); blueprint (B15); registry (B16); router (B17). Removed: registry (B1 to B4, B9), metadata (B8), apps (B12), definitions (B14), provider and meter at B7, and meter at B16, a modifier of `MeterRegistry`.
- **Confluence, test 3.** Removed as terms here: database, app, registry. Removed as only in passing: provider, proxy. Standing: meter, blueprint and router.
- **After answer 57.** R4 stands, so test 3 removes only the names already a term here. Core's shortlist gains dispatch, exporter, provider, processor and backend, and confluence's gains provider and proxy; they were put in answers 58 to 60.
- **Test 2** removed nothing.
- **Logger factory.** Question 45 told the maintainer that logger factory survived whether or not names of a part below or one word of a compound passed test 1. The reading "test 1 is applied per named component" (R2) then removed it, because research 24's A13 names `capture_logs`, `ReturnLogger` and `CapturingLogger` as the test forms, which are loggers and a processor chain, not a factory. The row's cells read "Holds / Replaceable; the test form is scoped / Holds: `capture_logs`, `ReturnLogger`, `CapturingLogger`". The name was never put until question 67, found by the adversarial review.

How every cell was read for test 1, with these readings. The shortlist page shows the agent's first reading, by whole rows, before answers 43 and 45; this ledger replaces it. "Below" is a part below what is installed; "modifier" is a word of a compound that is not its head.

| Row | Name, and how it is read | Test 1 |
| --- | --- | --- |
| A1 | logger | Fails: part 2, "Fails: once per program" |
| A2 | subscriber; dispatch and dispatcher, what `set_default` installs, with the test form inside it; collector, for `Collect` | All pass |
| A3 | recorder; exporter, another name for the `Recorder` | Both pass |
| A4 | provider, head of `TracerProvider`; meter, sdk, modifiers; exporter, below | provider passes, part 2 "Replaceable only" and part 3 one level below; the rest fail |
| A5 | hub; client and transport, below | hub passes, part 3 one level below; client and transport fail here |
| A6 | allocator | Fails: part 2 |
| A7 | sink, client | Fail: part 1 only through the client, part 2 |
| A8 | drain, logger | Fail: part 1 only through the logger, part 3 in part |
| A9 | reporter | Passes, part 2 "Replaceable only" |
| A10 | handler | Passes, part 2 "Replaceable; scoped in the test form" read as replaceable |
| A11 | provider, sdk, exporter, metric reader, meter | Fail: part 2, "Fails: once per process" |
| A12 | client; transport, below | client passes, part 3 at the transport; transport fails |
| A13 | logger, the wrapped logger; logger factory; processor | logger and processor pass, part 2 "Replaceable; the test form is scoped" read as replaceable; logger factory fails, as the test forms named are loggers |
| A14 | backend | Passes, part 2 "Replaced for the test run, and per test" read as replaceable |
| A15 | provider | Fails: part 3, "In part" |
| A16 | provider, binding | Fail: part 2, part 3 in part |
| A17 | core, facility | Fail: part 1 only through the `Logger` |
| A18 | handler | Fails: part 1 only through the `Logger`, part 3 in part |
| A19 | registry, head of `MeterRegistry`; meter, modifier | registry passes, part 2 "Added and removed" read as replaceable; meter fails |
| A20 | provider, appender | Fail: part 2 for the provider, part 2 not shown for the appender |
| A21 | appender | Fails: parts 1 and 3 in part, part 2 not shown |
| B1 to B4 | registry | Fail: part 3 (B1, B2), not shown (B3), parts 1 and 3 (B4) |
| B5, B6 | provider, head of `MeterProvider`; meter, the `Meter` itself | Both pass; B5 within one SDK provider (a MAY) |
| B7 | provider, meter | Fail: part 3 for the global |
| B8 | metadata | Fails: part 3 |
| B9 | registry | Fails: part 3 not shown |
| B10 | database; proxy, head of `DatabaseProxy` | Both pass |
| B11 | database | Passes |
| B12 | apps | Fails: part 3 in order |
| B13 | app | Passes |
| B14 | definitions | Fails: parts 2 and 3 |
| B15 | blueprint | Passes, part 3 in reverse |
| B16 | registry, head of `MeterRegistry`; meter, modifier | registry passes; meter fails |
| B17 | router, head of `APIRouter` | Passes, part 3 in reverse |

The names research 24 gives, C1 to C36: logger, subscriber, dispatch, dispatcher, collector, recorder, exporter, provider, hub, client, transport, allocator, sink, drain, reporter, handler, backend, appender, binding, core, registry, meter, metadata, database, proxy, apps, app, definitions, blueprint, router, sdk, metric reader, logger factory, processor, facility and registerer. facility (zap's former word) and registerer (B2's `Registerer`) are in no row that passes test 1.

Dialog 2, three multi-select questions: the shortlist rounds. Each name's description is quoted after the answer.

46. **Core's shortlist, round 1.** "Set e, core's shortlist, round 1 of 2 (names in research 24's table order). Core must be renamed (open question 18 settles it). Pick any number; the picks go to a last question that holds at most three. You may also name any other word. Formed by the rule as you and Neon settled it: all three tests, with readings recorded in the hand-back. No comparable justifies a name; research 24 ranks none."
    - **Answer:** "recorder"
    - "subscriber": "tracing's Subscriber (A2), installed for a closure or guard, tested with MockSubscriber. No reason for the word found. Not a std or Python name; no crate named subscriber; no product owns it; unused here."
    - "dispatcher": "tracing's Dispatch, "dispatcher" (A2), what set_default installs, with test subscribers inside it. No reason found. Crate dispatcher 0.0.0 and PyPI dispatcher 1.0 exist; no product owns the bare word; unused here."
    - "recorder": "metrics' Recorder (A3), with DebuggingRecorder for tests. The crate's docs explain "recording" (no named speaker). Crate and PyPI project of the name exist; unused here, though the spec says a fake core "records" writes."
    - "None of these": "No name from this round."
47. **Core's shortlist, round 2.** "Set e, core's shortlist, round 2 of 2. Pick any number, as in round 1; the picks join round 1's at the last question."
    - **Answer:** "reporter, hub"
    - "hub": "sentry's Hub (A5), run with Hub::run, a test transport below it. No reason found. Marks contain it: Docker Hub, Artifact Hub; no one owns the bare word. Crate hub and PyPI hub (Activeloop Deep Lake) exist; unused here."
    - "reporter": "fastrace's Reporter (A9), replaceable, with TestReporter. No reason found; a rename from Collector is recorded. No crate named reporter; PyPI reporter 0.1.2 exists; unused here."
    - "None of these": "No name from this round."
48. **Confluence's shortlist.** "Set e, confluence's shortlist (one round). Confluence may be kept: you wrote "the name is accurate, and I like it, but I'm open to alternatives". What it already means elsewhere (research 16, N1): Atlassian's product and word mark; Confluent, Inc., a near name, now an IBM company; and the CALM theorem's "confluence", an operation whose outputs don't depend on the order and batching of its inputs. Pick any number of the names below; the last question holds at most two beside the two ways of keeping confluence (kept and final, or kept and still open), and is put even if you pick none."
    - **Answer:** "router, also keep Confluence in the running."
    - "meter": "OpenTelemetry's Meter (B5, B6), the object instruments are declared against, from a global provider, bound to real instruments later. No reason for the word found. Crate meter and PyPI meter exist; unused here."
    - "blueprint": "Flask's Blueprint (B15), which holds part 3 in reverse: it is registered on an app. Reason found in Flask's docs. Palantir's Blueprint UI toolkit and Unreal's Blueprint Visual Scripting share the name; unused here."
    - "router": "FastAPI's APIRouter (B17), part 3 in reverse: included in an app. No reason found; an analogy only. Crate router (Iron) and PyPI router exist; unused here."
    - "None of these": "No name; the last question still offers the two ways of keeping confluence."

Question 46 said the rule was "as you and Neon settled it". That is not what happened: the maintainer left readings R1 to R3 and the question of a part below or a word of a compound to the agent (answers 43 and 45); Neon advised, and the agent decided (above). Core's picks numbered three, so they fit its last question with no repeat. Confluence's note "also keep Confluence in the running" is met by its last question, which holds router beside the two ways of keeping it. No word was chosen for both.

Dialog 3, two questions: the last questions.

49. **Core's last question.** "Set e, core's last question: what is core renamed to? Your picks: recorder, hub and reporter. Open question 18 settles that core is renamed; establish is final. A new name replaces core everywhere it means this component: in the specification (64 uses of the word, and CoreKind, EstablishProductionCore, EstablishFakeCore, AcceptRowOnFakeCore, FakeCoreRecordsWrite, FakeCoreRecords, Run.core and the core parameter of HostEstablishes; open questions 23, 34 and 35 included), and in the glossary. Core meaning the libtransect crate is not touched. None of the three is used in the specification today. Each preview shows open question 18 and the Vocabulary sentence as they would read, with confluence as it stands today. The whole of set e is shown for confirmation before it is carried. No comparable justifies a name."
    - **Answer:** "reporter". Its description: "fastrace's Reporter (A9), replaceable, with TestReporter. No reason found; a rename from Collector is recorded. No crate named reporter; a PyPI project exists." Its preview:

      ```text
      open question "18. Is there a better name than confluence?
      Settled: establish is final, and what was called the core is
      named the reporter. Confluence is a well-known product. Until
      decided, this module uses confluence."

      Vocabulary:
      --   confluence: the object, created at global scope, that tables
      --   are declared against. reporter: what establish gives a
      --   confluence for its duration, the production reporter or a fake
      --   reporter. run: one establish.
      ...
      --   The name confluence is provisional, and establish and reporter
      --   are final (open question 18).
      ```

    - The other options were "recorder", "hub" and "Leave it open".
50. **Confluence's last question.** "Set e, confluence's last question. You picked router and asked to keep confluence in the running. Router: FastAPI's APIRouter (B17), which holds part 3 of the kind test in reverse (it is included in an app); no reason found, an analogy only. Confluence: Atlassian's product and word mark, Confluent Inc. a near name, and the CALM theorem's "confluent" operations (research 16, N1). A new name replaces confluence everywhere (133 uses of the word, and Confluence, Confluences, CreateConfluence, DeveloperCreatesConfluence, ForkCopiesConfluence, InheritedConfluenceCarriesState, InheritedConfluencesStayInert, OneRunInForcePerConfluence, and the confluence fields of Table, ClientHandle and Run; open questions 22, 23 and 24 included), in the glossary, and in ticket 32. Each preview shows open question 18 and the Vocabulary sentence with core as it stands today. No comparable justifies a name."
    - **Answer:** "Kept and final". Its description: "Confluence stays, and is no longer provisional; the glossary drops its mark." Its preview:

      ```text
      open question "18. What is core renamed to? Settled: establish
      and confluence are final, and core is renamed. Core already names
      the libtransect crate here. Until decided, this module uses core."

      Vocabulary:
      --   ... The name core is provisional, and establish and
      --   confluence are final (open question 18).
      ```

    - The other options were "router" and "Kept, still open".

Dialog 4, one question: the whole of set e, put for confirmation before it was carried.

51. **Set e, confirmed before it was carried.** "Set e, confirm before it is carried. Answers 49 and 50 together answer open question 18 whole (core is the reporter; confluence and establish are final), so it is removed and the count of open questions goes from 31 to 30. Every use of "core" in the specification means this component (I checked all of them), so all are renamed. The handbook's other uses of "core" mean the libtransect crate and are untouched. One fact research 24's clash test didn't see, because it checked the noun "reporter" only: the specification already uses "report" for other things. The data writer "reports itself as failing"; a FailureEpisode's status is counting or reported, ended by ReportEpisodesAtEnd; and TwoChannels says "The client reports on itself through this snapshot". None of these would be renamed. The joining words are mine."
    - **Answer:** "Carry as shown". Its description: "Carries every edit in the preview, in one commit." Its preview:

      ```text
      docs/specs/transect-client.allium
      - open question 18: removed.
      - Vocabulary: "reporter: what establish gives a confluence for its
        duration, the production reporter or a fake reporter." and "The
        names confluence, establish and reporter are final."
      - core -> reporter wherever it is the component (Scope, Includes,
        comments, open questions 23, 34, 35): "the production reporter",
        "a fake reporter", "other than the production and fake reporters".
      - CoreKind -> ReporterKind; Run.core -> Run.reporter; the core
        parameter of HostEstablishes -> reporter; EstablishProductionCore
        -> EstablishProductionReporter; EstablishFakeCore ->
        EstablishFakeReporter; AcceptRowOnFakeCore ->
        AcceptRowOnFakeReporter; FakeCoreRecordsWrite ->
        FakeReporterRecordsWrite; FakeCoreRecords -> FakeReporterRecords.

      docs/project/glossary.md
      - The sentence "Of the two marked provisional, core is to be
        renamed and confluence may be." is removed.
      - | Confluence | The object, created at global scope, that tables
        are declared against. |
      - | Establish | The block that gives a confluence a reporter for its
        duration. |
      - | Reporter | What establish supplies: the production reporter, or
        a fake reporter in tests. |

      docs/how-to/work-with-the-specs.md: "carries 30 open questions"

      Ticket 32: "with the fake core" -> "with the fake reporter".
      ```

    - The other options were "Put the name again" and "Not as shown".

#### After the sets, 2026-12-04

Before this dialog the tickets not yet handed back were swept with `rg` for open questions 10, 18, 20 and 27, `SharedHandle`, the old identifiers and "core". Tickets 08 and 31 cite changed text; tickets 27 and 28 say "core" for the `libtransect` crate, which is unchanged. The descriptions of the first three questions held the exact text each option leaves.

Dialog 1, four questions.

52. **`CONTEXT.md`.** "After the sets: which lines of .scratch/client-spec/CONTEXT.md should change? A ticket edits CONTEXT.md only as you choose, in a commit of its own. Each option's description holds the exact text it leaves. Tick each to apply; unticked ones stay as they are. Line 29 (one behaviour for Rust and Python; the confluence, establish and client-handle shape) and the uses of confluence (lines 123, 126, 227) are not stale, since confluence is kept and you counted one-at-a-time as one behaviour, so they are not offered."
    - **Answer:** "ask Neon (via agy). Pick the options that are most well aligned with our goals and meaning. You can escalate to me"
    - Option "Line 231: reporter": ""Its `HostEstablishes` with the production reporter fails the `is_inherited` and `fork_child` guards: loud, no run.""
    - Option "Namespaces: dated note": "Appended to the namespaces leaning: "On 2026-12-04 the maintainer decided (ticket 26) that every table belongs to exactly one namespace, which its declaration names, with no default; what a namespace promises beyond a name is still open question 9.""
    - Option "Failure posture: note": "Appended to "Where a choice was delegated": "Since 2026-12-04 the maintainer has taken a view on parts of it (ticket 26): whether a declaration refused during a run should fail loudly is open question 36, and that a write through a closed handle raises in the Python client is settled in open question 37.""
    - Option "Research table: 32, 33": "Two rows: "| 32 | `research/32-how-third-party-libraries-declare-tables.md` |" (written only if ticket 32 cites a comparable) and "| 33 | `research/33-how-each-client-could-hold-a-handle-to-its-thread-or-task.md` |"."
53. **`REVIEW.md`.** "After the sets: .scratch/client-spec/REVIEW.md names the tickets it covers in three places, and none names ticket 26, 32 or 33. This ticket followed it anyway (its answers are recorded before the first review). Tick each to apply."
    - **Answer:** "ask Neon (via agy). Pick the options that are most well aligned with our goals and meaning. You can escalate to me"
    - Option "Precondition, line 8": ""- **The maintainer's answers, for a proposal ticket and tickets 11, 20 and 26.**""
    - Option "Table of lenses": ""| Research: 01, 02, 12 to 17, 19, 21 to 24, 27 to 31 and 33 | Sources and reasoning |" and "| Proposals, and tickets 09, 11, 20 and 26: 03 to 11, 20, 26 and 32 | Conformance and breakage |""
    - Option "Heading, line 36": ""### The lenses for proposals and for tickets 09, 11, 20 and 26""
54. **Other tickets.** "After the sets: tickets not yet handed back that cite text an answer changed. Tick each to apply; each description holds the exact new text."
    - **Answer:** "ask Neon (via agy). Pick the options that are most well aligned with our goals and meaning. You can escalate to me. Also you need to pull the latest from origin/main. Also note that tickets 27 and 30 need to be updated once they merge (they are currently in progress."
    - Option "08, line 12": ""Any establish of the production reporter in that child fails loudly, at any location.""
    - Option "08, line 48": ""- Open question 23: whether a fake reporter may be established on an inherited confluence in a forked child.""
    - Option "31, line 19": ""- **A table is known by its namespace and name**, and every table belongs to exactly one namespace, which its declaration names, with no default (decided in ticket 26); a namespace is a name only, until open question 9 is decided.""
55. **`.scratch/prototype-confluence/`.** "After the sets: .scratch/prototype-confluence/ is a throwaway sketch kept as a record by your exception to AGENTS.md. It uses "core" about 140 times, and one file is named scene_tests_with_fake_core.py. What becomes of it now that core is the reporter?"
    - **Answer:** "Rename throughout". Its description: "core becomes reporter in every file, and scene_tests_with_fake_core.py becomes scene_tests_with_fake_reporter.py." Its preview:

      ```text
      Production(location) and Fake() stay; the Core protocol becomes
      Reporter, establish(core) becomes establish(reporter), and every
      comment and README line follows.
      ```

    - Option "Leave as a record": "Unchanged: it records the sketch as written."
    - Option "Note in its README": "One sentence under "Where its claims end"; the sketch keeps its words."
    - Option "Rename throughout": "core becomes reporter in every file, and scene_tests_with_fake_core.py becomes scene_tests_with_fake_reporter.py."

Before the after-sets edits were made, `origin/main` was merged into this branch at the maintainer's request (answer 54), bringing tickets 28, 29 and 31's hand-backs and research files; none touched a file this ticket changes. Ticket 31 was then handed back, so its line 19 became a record and was not edited.

Answers 52 to 54 left the choice to the agent, with Neon's advice, and allowed escalation. Neon (`agy`, `gemini-4-neon-high`, conversation `9f56b5da-141a-46a9-9167-bbc57f10e863`) ran as before, in default mode from a scratch directory, writes denied, prompts not skipped; the copies' hashes and `git status` were unchanged. It advised applying every option, with two corrections: the failure-posture note overstated open question 36, on which the maintainer recorded a question and took no view; and ticket 08 records later changes as dated notes at its head rather than by editing its text. It found ticket 30's line on open question 10 stale. The agent's choices:

- **`CONTEXT.md`**, in a commit of its own: every option, with the failure-posture note in Neon's words: "Since 2026-12-04 (ticket 26), two parts are no longer left to that delegation: whether a declaration refused during a run should fail loudly is open question 36, and that a write through a closed handle raises in the Python client is settled (not yet modelled) in open question 37."
- **`REVIEW.md`**, in a commit of its own: every option, as offered.
- **Ticket 08:** a dated note at its head in place of the two edits offered, following the notes tickets 11 and 20 added there: "**Note added on 2026-12-04 by ticket 26.** The specification now calls the core the reporter: "the production core" and "a fake core" below are the production reporter and a fake reporter, and the rules named for them are renamed to match. Open question 23 is otherwise unchanged."
- **`.scratch/prototype-confluence/`:** renamed throughout, as answer 55 chose, in a commit of its own.

Tickets 27 and 30 were in progress on other branches, and the maintainer noted they "need to be updated once they merge". They merged into `origin/main`, and this branch took them in commit `642105b`. Ticket 27 and its research file cite nothing this ticket changed. Ticket 30 gained a dated note at its head, since its research file cites open question 10, which this ticket decided and removed, open question 20, which it largely settled, and the identifiers `AcceptRowOnFakeCore` and `surface FakeCoreRecords`, now renamed. The research file is unchanged.

#### Set e, put again, 2026-12-04

Before the adversarial review, the agent found that its reading of answer 44 rested on an inference, and put it back.

56. **Set e, whether R4 stands, put as a correction.** "Set e, a correction. On the readings question you ticked only R5, and I took R4 as not standing. But that question said only "Tick each that stands", not that an unticked one does not (only the tests question said that), so this was my inference. R4 was: test 3 keeps a name that only occurs in passing in this repository. Without R4, these names were removed and never put to you. Core: dispatch (a GitHub Actions workflow dispatch here), exporter (OpenTelemetry SDK's), provider (an AI tool vendor whose files the repository carries), processor (the OpenTelemetry SDK's batch processor) and backend (only in build-backend). Confluence: provider, and proxy (rustup's proxy for cargo). You chose reporter from subscriber, dispatcher, recorder, hub and reporter, and kept confluence as final; both are carried."
    - **Answer:** "ask me the original question again.  The way you framed it here is confusing. but first ask codex for advice."
    - Option "R4 doesn't stand": "Your unticked box meant no. The shortlists, reporter and confluence stand as carried; the hand-back records this answer."
    - Option "R4 stands": "The names above join the shortlists. Core's shortlist and last question are put again with them, and confluence's last question with provider and proxy; the rename is redone if you choose differently."
    - Option "Leave it open": "R4 stays unanswered. By the ticket's rule no name should then have been put, so the rename and confluence's answer are reopened, and open question 18 returns until R4 is answered."

As asked, Astra (Codex, `gpt-6-astra`, read-only, session `01a244e5-136c-7b50-997c-85e8778ff638`) was given research 24's "Other meanings", the glossary and a neutral prompt, and asked for advice. A first run waited on standard input for 82 minutes and was stopped; the second ran with it closed. Astra advised that R4 should stand, since a clash test should exclude names that already denote another concept here, not every word found in the repository; it judged the clash risk negligible or small for dispatch, provider, backend and proxy, and modest for exporter and processor, which readers comparing with OpenTelemetry might mistake for that system's parts. The question was then put again, plainly.

57. **Set e, names only mentioned in passing.** "Set e, the earlier readings question, put again more plainly. The shortlist's third test removes a name that already MEANS something in this repository (collector, client, core, binding, app, definitions, database, registry, logger, handler). Some other candidate names only APPEAR here in passing, meaning something unrelated: dispatch (a GitHub Actions "workflow dispatch"), exporter (OpenTelemetry's, in research notes), provider (an AI tool vendor whose instruction files the repository carries), processor (OpenTelemetry's batch processor, once), backend (only inside "build-backend") and proxy (rustup's proxy for cargo). Should names like these stay on the shortlist? Earlier you ticked only the other reading (R5, several picks per question), which stands either way. Astra's advice (Codex, gpt-6-astra, asked neutrally): keep them. The test should exclude names that already mean something here, not every word mentioned in passing. It sees little or no clash risk for dispatch, provider, backend and proxy, and some for exporter and processor, which readers comparing with OpenTelemetry could mistake for that system's parts."
    - **Answer:** "Keep them". Its description: "They join the shortlists: core gains dispatch, exporter, provider, processor and backend; confluence gains provider and proxy. Core's last question (reporter is carried today) and confluence's (kept and final today) are put again with them; nothing changes unless you choose differently."
    - The other options were "Remove them" and "Leave it open".

Dialog 2, three multi-select questions: shortlist rounds for the names answer 57 added. Each name's description is quoted after the answer.

58. **Core's added names, round 1.** "Set e, core's shortlist, added names, round 1 of 2 (research 24's table order). These join because you kept names that only appear here in passing. Pick any number; your picks go to core's last question beside reporter, which is carried today. That question holds at most three, so if you pick more than two here and in round 2, the picks are narrowed first. No comparable justifies a name."
    - **Answer:** none. The result returned no answer for this question, and the agent took it as no pick, which the next question said.
    - "dispatch": "tracing's Dispatch (A2), what set_default installs. No reason for the word found. Here: a GitHub Actions workflow dispatch, in the release how-to. Crate dispatch (Apple's Grand Central Dispatch wrapper, 48M downloads); Netflix's Dispatch tool."
    - "exporter": "metrics' Recorder, "also called exporters" (A3). No reason found. Here: once, OpenTelemetry's exporter, in CONTEXT.md; Astra flags possible confusion with OpenTelemetry's exporter, a part below its provider."
    - "provider": "OpenTelemetry Rust's TracerProvider (A4), replaceable. Reason found: OpenTelemetry chose "Provider" over "Registry" and "Factory" (OTEP 76; spec PRs 422, 449). Here: an AI tool vendor whose instruction files the repository carries."
    - "None of these": "No name from this round."
59. **Core's added names, round 2.** "Set e, core's shortlist, added names, round 2 of 2. Pick any number, as in round 1."
    - **Answer:** "processor, Or reporter."
    - "processor": "structlog's processors (A13), the configured pipeline. No reason found. Here: once, OpenTelemetry's batch processor, in CONTEXT.md; Astra flags possible confusion with it. Python's platform.processor() exists."
    - "backend": "Django's email backend (A14), replaced for the test run and per test, with the locmem backend. No reason found. Here: only inside build-backend (maturin). Python's readline.backend exists."
    - "None of these": "No name from this round."
60. **Confluence's added names.** "Set e, confluence's shortlist, added names (research 24's table order). You kept confluence as final, having picked router as the alternative. Pick any; your picks go to confluence's last question beside router and the two ways of keeping confluence. That question holds at most two names, so if router and two picks don't fit, they are narrowed first. If you pick none, confluence stays final and nothing is put again."
    - **Answer:** "None of these, We are sticking with Confluence.  "
    - "provider": "OpenTelemetry's MeterProvider (B5, B6), global, from which meters are obtained. Reason found: "Provider" over "Registry" and "Factory" (A11). Here: an AI tool vendor whose files the repository carries. Also offered for core."
    - "proxy": "Peewee's DatabaseProxy (B10): declared against, later initialised with a real database. No reason found. Here: rustup's proxy for cargo. Python's weakref.proxy exists."
    - "None of these": "Confluence stays final."

The descriptions above left out crate and PyPI facts the ticket requires ("the description states it"), found by the adversarial review. Research 24 records, for blueprint, a crate and a PyPI project; for dispatch, a PyPI project; and for exporter, provider, backend, proxy and processor, a crate and a PyPI project of each name. Question 50 left out what research 16's N1 records for confluence: crate `confluence` 0.4.1, an Atlassian API client for Rust; 14 crates and 134 PyPI project names containing "confluence"; PyPI project `confluence` 0.1, "A Python API to Confluence"; and PyPI `confluent` 0.3.2, unrelated to Confluent, Inc. Question 46's description of subscriber also left out PyPI project `subscriber` 0.1 (research 24). Question 68 said FastAPI's APIRouter was "included in an app rather than declared against"; research 24 (B17) says a router is declared against (`@router.get(...)`) and, in reverse, included in an app. None of these removes a name. Confluence's last question and core's were put again with them, as questions 68 and 69.

Dialog 3, one question: core's last question, put again.

61. **Core's last question, put again.** "Set e, core's last question, put again. Round 1 (dispatch, exporter, provider) came back with no answer, so I've taken it as no pick; name one under Other if you meant to. In round 2 you wrote "processor, Or reporter." Confluence stays final, as you said. Reporter is carried today. If processor is chosen, every "reporter" (48 uses, and ReporterKind, EstablishProductionReporter and the other identifiers) becomes processor, as do the glossary, CONTEXT.md's line on scenario 3, ticket 08's note, ticket 32 and the prototype. Facts for each: "processor" already appears once in the specification, in OnsetThenTotal's basis ("OpenTelemetry Rust's rule for a full queue in its batch processors"), and Astra flags possible confusion with OpenTelemetry's processor, a part inside its pipeline. "Report" already appears in the specification for other things (the data writer "reports itself as failing", FailureEpisode's "reported" status, TwoChannels' "reports on itself"). Neither word is otherwise a term here. Open question 18 stays removed either way."
    - **Answer:** "reporter". Its description: "Keeps what is carried. fastrace's Reporter (A9); no reason for the word found." Its preview:

      ```text
      Vocabulary (unchanged):
      --   confluence: the object, created at global scope, that tables are
      --   declared against. reporter: what establish gives a confluence for its
      --   duration, the production reporter or a fake reporter. run: one establish.
      ...
      --   table, within one tenant marking. The names confluence, establish and
      --   reporter are final.
      ```

    - The other option was "processor".

The specification was not changed by answers 57 to 61: reporter and confluence stand as carried in answers 49 and 50.

The adversarial review found that question 61 did not hold "Leave it open", which the ticket's rule for core's last question requires, and did not state processor's crate and PyPI project. Recorder and hub, picked in answers 46 and 47, were not among its options because answer 49 had chosen reporter over them, and question 58 said new picks would go beside reporter, and question 59 said to pick as in round 1. It was put again as question 69.

#### After the adversarial review, round 1, 2026-12-04

The first round of review (below) found that four questions had been put with evidence or facts that were wrong or missing, and that two approved texts could be read more narrowly or pointed better. Each was put again or put for the first time. The record corrections beside answers 2, 13 and 35, and in set e, say which.

Dialog 1, four questions: the corrected evidence for open question 20, and two wordings.

62. **Open question 20, two columns of one name, put again** "Q62. Open question 20, two columns of one name (put again because the evidence is now corrected). When this was first asked, the comparables listed as refusing it were really research 21's list for a key column that repeats, which is a different check. For a declaration that lists two columns of one name, research 21 reports these refuse it: PostgreSQL (heap.c, "column name ... specified more than once"), DuckDB (read from the code, not run, for names differing only in case), Iceberg ("multiple fields for name"), SQLite, Avro, BigQuery, Delta (case duplicates) and client_golang's label names (prom-7). These don't refuse it: OpenTelemetry's repeated attribute key, where the later value overwrites the earlier (otel-8), and client_python's label names (read, not run). No stated reason is quoted for either side, and it isn't known what the collector or the final store accepts. You chose 'Refused' before, and the specification carries that. No comparable justifies any option. Which should open question 20 say?"
    - **Answer:** "Refused (as carried)". Its description: "No change. Informs: PostgreSQL, DuckDB (Inferred), Iceberg, SQLite, Avro, BigQuery, Delta, client_golang (prom-7); no reason found. Cost: one more cause of refusal, which the rules don't model yet." Its preview:

      ```text
      open question "20. ... A declaration is refused, when it is
      made, if a name in it holds any other character, is longer
      than a limit, or is a reserved word; if it lists two columns
      of one name; if its key holds a column that is not integer or
      text, ... The limit and its unit, which words are reserved,
      and which names the client's fields have, which follows the
      hand-over's form (open question 15), are open. ..."

      (no change)
      ```

    - The other options were "Not refused" and "Leave it open".
63. **Open question 20, key types, put again** "Q63. Open question 20, key types (put again because the evidence is now corrected): which of boolean, integer, text, bytes and timestamp may form a key? You've already refused float and json. Research 21: boolean is allowed by every comparable that lists key types, including Protocol Buffers' map keys ("any integral or string type, including bool", pb-4). Bytes is allowed by Iceberg, BigQuery and PostgreSQL, and (Inferred) by Paimon, DuckDB and OpenTelemetry's attribute values; only Protocol Buffers' map keys refuse it, and no reason was found. Timestamp is allowed by Iceberg, PostgreSQL and BigQuery, and (Inferred) by Paimon and DuckDB; OpenTelemetry's attribute values have no timestamp type. No comparable refuses integer or text. When this was first asked, 'Integer and text only' was described as informed by Protocol Buffers, but protobuf refuses only bytes among these, so no comparable refuses boolean or timestamp. No comparable justifies any option. Which should open question 20 say?"
    - **Answer:** "All five may". Its description: "Informs: Iceberg, BigQuery, PostgreSQL, and Paimon, DuckDB, OpenTelemetry (Inferred). Cost: none beyond the open questions on each type's same_key." Its preview:

      ```text
      open question "20. ... if it lists two columns of one name;
      if its key holds a float or json column, or an optional
      column, names a column it does not declare, or names one
      column twice; if it declares a keyed state table with an
      empty key; ..."

      (the clause on two columns of one name follows Q62)
      ```

    - The other options were "Bytes refused", "Integer and text only" and "Leave it open".
    - **Correction (adversarial review, round 2, 2026-12-05):** four statements in question 63 and in this description were wrong or incomplete; the answer stands. (1) "any integral or string type, including bool" is research 21's paraphrase, not a quotation of pb-4, which says "any integral or string type (so, any scalar type except for floating point types and `bytes`)". (2) Research 21 says that Protocol Buffers' map keys admit only integral and string types and that OpenTelemetry's attribute values have no timestamp type, so neither allows a timestamp key; "no comparable refuses boolean or timestamp" meant only that none is shown refusing one with a reason. (3) Research 21 records that Iceberg's reviewers questioned boolean keys ("you could effectively only have three records: true, false, and null", ice-13) and kept them, and that the Iceberg and PostgreSQL findings on boolean and bytes were read from the code, not run. OpenTelemetry (Inferred) informs boolean and bytes only. (4) "Cost: none beyond the open questions on each type's same_key" was wrong: no open question covers same_key for any type. same_key is one of the specification's black-box functions, and research 21 lists as unknown only its treatment of NaN, -0, JSON text and an absent value. The cost of "All five may" is none that the specification records.
64. **Open question 36, wording** "Q64. Open question 36, wording. The approved sentence says research 23 "found no stated reason that transfers for a loud refusal at that time, and none against one that transfers whole". Research 23 actually says it of a declaration made while a run is in force that is not part of the host's start-up (its L4 notes that such a declaration may still be part of start-up), and it says it separately by cause: nothing that transfers for a conflicting redeclaration, and nothing at all for an omitted tenant scope. It also says the reasons against a loud refusal "do not transfer whole either". Neither option changes what's decided; the @guidance sentence is the same under both. Which wording should open question 36 carry?"
    - **Answer:** "Keep as approved". Its description: "No change. Cost: the sentence is broader than research 23's finding." Its preview:

      ```text
      open question "36. Should a declaration refused while a run
      is in force fail loudly, as one refused at start-up does?
      The research in .scratch/client-spec/research/23-a-
      declaration-refused-during-a-run.md informs this: it found
      no stated reason that transfers for a loud refusal at that
      time, and none against one that transfers whole. Third-party
      libraries are expected to declare tables, ..."

      (no change)
      ```

    - The other options were "Correct it" and "Leave it open".
65. **Open question 37, pointers** "Q65. Open question 37, pointers. You settled that in Python a write through a handle whose block has ended raises. Three comments still say otherwise without pointing to 37: the comment over ClientHandle ("a write through a handle whose block has ended is discarded and counted"), the comment over Writing ("None fails, none blocks and none returns anything to the caller") and the guarantee EveryWriteIsCountedOnce ("A write that is not accepted is counted once"). NeverFailsNeverBlocks already says "The one exception is settled in open question 37." Should the same pointer go in those three? This changes no rule."
    - **Answer:** "Add the pointers". Its description: "The three comments point to open question 37. Cost: three comments get longer." Its preview:

      ```text
      -- ... It works only inside its block: a write through a
      -- handle whose block has ended is discarded and counted;
      -- open question 37 settles that the Python client raises
      -- for it.
      entity ClientHandle {

      -- ... Each is counted once. None fails, none blocks and none
      -- returns anything to the caller, except that, for a write
      -- through a handle whose block has ended, open question 37
      -- settles that the Python client raises. ...

      @guarantee EveryWriteIsCountedOnce
          -- ... until open question 24 is decided, this module
          -- gives it no outcome and does not count it. Whether the
          -- write through a closed handle that the Python client
          -- raises for is still counted is open question 37.
      ```

    - The other options were "Leave the comments" and "Leave it open".

Carried. Answers 62 and 64 keep what the specification says. Answer 63 changes open question 20's clause on a key to "if its key holds a float or json column, or an optional column, names a column it does not declare, or names one column twice", as its preview shows. Answer 65 adds the three pointers to open question 37 as its preview shows, with the comment over Writing re-wrapped. No rule changed.

Dialog 2, three questions: the Python check, logger factory and confluence.

66. **Open question 27, the Python check, put again** "Q66. Open question 27, does the Python client check the rule? (Put again because the evidence is now corrected.) The rule you settled: a handle is used only by the thread or task that opened it. You chose 'Documentation only', and its cost was given as "what it does is undefined". That wasn't from the research: research 22 says only that in Python "the refusal could be documentation alone, or a run-time check that, to keep the promise, could not raise, such as a discard and a count like a write through a closed handle; no comparable surveyed does the latter", and that how PyO3 lets a class be shared between Python threads "was not surveyed". What a PyO3 class does when it's used from a second thread is what ticket 33 will research; it may turn out to be defined, for example a refusal or internal locking. Since then you've settled (answer 36) that a write through a closed handle raises in Python. No comparable justifies any option. How does the Python client hold a caller to the rule?"
    - **Answer:** "Documentation only". Its description: "As carried. Python documents the rule and checks nothing. Cost: a breach goes unseen; what it then does isn't known until ticket 33 reports." Its preview:

      ```text
      open question "27. How does the Rust client hold a caller to
      using a handle only on the thread or task that opened it? ...
      Settled: a handle is used only by the thread or task that
      opened it, and the Python client states this in
      documentation and does not check it. ..."

      @guarantee OneThreadOrTaskPerHandle
          -- ... The Python client states this in documentation
          -- and does not check it; how the Rust client holds a
          -- caller to it is open question 27.

      (no change)
      ```

    - The other options were "Check; discard and count", "Check that raises" and "Leave it open".
    - **Correction (adversarial review, round 2, 2026-12-05):** question 66 did not repeat what question 35 had put: sqlite3 raises when a connection is used from another thread (research 22, B5; its stated reasons are older SQLite versions and, now, the wrapper object's own state and compatibility), and a raise contradicts NeverFailsNeverBlocks as written for opening, closing and writing. Nor did it say that, if ticket 33 finds that PyO3 itself refuses a use from a second thread, whether "does not check it" still describes that is not settled. The answer stands.
67. **Set e, logger factory** "Q67. Set e, core's shortlist: logger factory. In question 45 I told you logger factory would survive either way. Then the reading you left to me (test 1 applies to each named component, not to a whole row) removed it, because research 24's A13 names capture_logs, ReturnLogger and CapturingLogger as the test forms, and those are loggers and a processor chain, not a factory. It was never put to you. The row: structlog, "wrapped logger, logger factory, processors" / Holds / Replaceable; the test form is scoped / Holds. structlog's configure takes a logger_factory: "you configure a *factory* using the `logger_factory` keyword". No reason for the word was found. There's no crate named logger-factory or logger_factory and no PyPI project named logger-factory (logger_factory wasn't fetched). Not in Rust's std or Python's. SLF4J's entry point is the class org.slf4j.LoggerFactory. It isn't a term in this repository. Does logger factory join core's shortlist?"
    - **Answer:** "Stays removed". Its description: "No change; core's last question holds reporter and processor." Its preview:

      ```text
      (no specification change; core's last question, next,
      holds reporter, processor and "Leave it open")
      ```

    - The other options were "Joins the shortlist" and "Leave it open".
    - **Correction (adversarial review, round 2, 2026-12-05):** the description of "Stays removed" stated no cost. Its cost: logger factory is not offered as a name for core again, though research 24 records no reason against it, as it records none for the word. The question's quotation of row A13 ("Holds / Replaceable; the test form is scoped / Holds") shortened its third cell, which reads "Holds: `capture_logs`, `ReturnLogger`, `CapturingLogger`".
68. **Confluence's last question, put again** "Q68. Set e, confluence's last question, put again with the facts the first asking left out. Confluence (research 16's N1): Atlassian's product and word mark; Confluent, Inc., a near name, now an IBM company; the CALM theorem's 'confluent' operations; crate confluence 0.4.1, "Access and modify Atlassian Confluence pages from Rust" (11,061 downloads, last updated 2019), and 14 crates with 'confluence' in their name, each about Atlassian Confluence; PyPI project confluence 0.1, "A Python API to Confluence", and 134 PyPI project names containing 'confluence'; PyPI confluent 0.3.2, unrelated to Confluent, Inc. Router: FastAPI's APIRouter (B17), included in an app rather than declared against; no reason found, an analogy only; crate router 0.6.0, "A router for the Iron framework" (1.1M downloads, last updated 2017), and PyPI router 0.1, a URL routing library (2010). A new name replaces confluence everywhere: 108 lines of the specification, the identifiers Confluence, CreateConfluence, DeveloperCreatesConfluence, ForkCopiesConfluence, InheritedConfluenceCarriesState, InheritedConfluencesStayInert and OneRunInForcePerConfluence, and the glossary. You chose 'Kept and final' and the specification carries it. No comparable justifies a name. What is the name?"
    - **Answer:** "Kept and final". Its description: "As carried. Cost: the clashes above stand; none removes the name." Its preview:

      ```text
      --   confluence: the object, created at global scope, that
      --   tables are declared against. reporter: what establish
      --   gives a confluence for its duration, ...
      --   ... The names confluence, establish and reporter are
      --   final.

      (no change; open question 18 stays removed)
      ```

    - The other options were "router" and "Leave it open".

Dialog 3, one question: core's last question, put again with "Leave it open".

69. **Core's last question, put again.** "Q69. Set e, core's last question, put again: what is core renamed to? (Question 61 left out 'Leave it open' and processor's crate and PyPI facts.) Reporter is carried today. reporter: fastrace's Reporter (A9), replaceable only, with TestReporter as its test form (hidden from the docs); no reason for the word found, though fastrace's rename from Collector is recorded. No crate named reporter; PyPI reporter 0.1.2, "Flexible text extraction from HTML in Python" (2012). Not in Rust's std or Python's. The specification already uses 'report' for other things (the data writer "reports itself as failing", a FailureEpisode's reported status). processor: structlog's processors (A13), the functions of its configured pipeline; no reason found. Crate processor 0.1.1 (4,251 downloads, 2023) and PyPI processor 0.10.0, "A microframework to build source -> filter -> action workflows" (2016). Python has platform.processor(). The specification already says 'processors' once, in OnsetThenTotal's basis (OpenTelemetry Rust's batch processors), and CONTEXT.md names the OpenTelemetry SDK's batch processor; Astra flagged possible confusion with OpenTelemetry's processor, a part inside its pipeline. You picked recorder and hub earlier, but answer 49 chose reporter over them. Logger factory stays removed (answer 67). No comparable justifies a name."
    - **Answer:** no option chosen. The maintainer's note, quoted in full as written: "Reporter is final. So is confluence.  Stop asking me about them."
    - The options were "reporter", "processor" and "Leave it open".

Carried. Answers 66 to 69 keep what the specification says: the Python client documents the rule and does not check it, logger factory stays off the shortlist, and confluence and reporter are final as carried in answers 49 and 50. The maintainer asked not to be asked about the two names again, and no later question puts them.

### The adversarial review

The review followed `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, one reviewer per lens, at one key moment: before hand-back, after answers 1 to 61 were recorded (answers 62 to 69 followed round 1 and were reviewed in round 2). The author is Claude Code running Opus 5.5 (`claude-opus-5-5`). Codex running Astra (`gpt-6-astra`, read-only) took the conformance lens, since that lens checks each carried text against the answer and preview recorded for it, and Codex reads the tracked files in place and quotes them by line. `agy` running Carbon (`gemini-4-carbon-high`) took the breakage lens, reading the specification before and after the branch as a whole, for interims and promises the carried text breaks. Carbon was used rather than Neon because Neon had advised on set e's readings and on the questions put after it, and a reviewer should not be checking its own advice. The `agy` reviewer ran from a copy of the files outside the worktree, in default mode, with writes denied in its settings; afterwards the copies' hashes, `git status` and `HEAD` were checked and unchanged. Each round was triaged by a separate Claude Code subagent, neither author nor reviewer.

#### Round 1, at `76686e3`

Conformance: Astra, Codex session `01a2450f-5da7-7f91-8624-ea4b07e257b4`. Breakage: Carbon, `agy` conversation `0afb19a0-4c57-4cd7-a5c7-92d55512f6aa`. Triage: a Claude Code subagent running Sonnet 5.5 (`claude-sonnet-5-5`); the first triage subagent, on Fable 5.2, stopped at a rate limit, and the triage was run again on Sonnet. The reviewers read a diff against an `origin/main` that had moved ahead of the branch, on which tickets 27 and 30 had since merged; the triage judged each claim against the files.

| # | Lens | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| C1, B4 | Both | The diff removes tickets 27 and 30 and their research, and the update the maintainer asked for once they merged is not made | Invalid as to the removal, an artefact of the stale base; valid in part as to the update | `origin/main` merged in `642105b`; a dated note added to ticket 30; ticket 27 cites nothing this ticket changed; the hand-back's line on the two tickets corrected |
| C2 | Conformance | Question 2 gave the evidence for a key column that repeats as the evidence for two columns of one name | Valid | A correction beside answer 2; put again as question 62, answered "Refused (as carried)" |
| C3, B7 (second part) | Both | Answer 26's chosen previews are not recorded | Valid | A note beside answer 26 says so and quotes the texts carried |
| C4 | Conformance | Question 61 did not hold "Leave it open" | Valid | A note after answer 61; put again as question 69, which the maintainer answered with a note: reporter and confluence are final |
| B1 | Breakage | `key: Set<String>` enacts "Taken once" and contradicts the "Until decided" of open question 20 | Invalid: the set and the refusal were each chosen with their text in the preview (answers 14 and 16) | The optional comment the triage offered is not applied: it restates answers 16 and 20 in a place no answer named |
| B2 | Breakage | Open question 20's refusals leave empty names and a leading digit unrefused | Invalid: "any further detail of that grammar" is open in the same sentence | None |
| B3 | Breakage | Open question 37 reopens what was settled, contradicts one behaviour for both clients, and leaves comments unmarked | Valid in part: three comments did not point to open question 37 | Put as question 65, answered "Add the pointers", and carried |
| B5 | Breakage | Question 13 misattributed Protocol Buffers' map keys; questions 1, 6 and 7 forced one rule on all names | Valid in part: question 13 only | A correction beside answer 13; put again as question 63, answered "All five may", and carried |
| B6 | Breakage | Answer 35's cost was not from the research; question 34 omitted `tokio::spawn`'s `Send` bound; the interim was changed | Valid in part: the cost "what it does is undefined" | A correction beside answer 35; put again as question 66, answered "Documentation only" |
| B7 (first part) | Breakage | Open question 36 states research 23's finding more broadly than research 23 does | Valid in part | Put as question 64, answered "Keep as approved" |
| B8 | Breakage | Set e: the shortlist rule was altered without putting it back, logger factory was dropped, crate and PyPI facts were left out, and question 58's empty answer was not put again | Valid in part: logger factory, the crate and PyPI facts, and question 46's "as you and Neon settled it" | Notes in set e; logger factory put as question 67, answered "Stays removed"; confluence put again as question 68, answered "Kept and final" |

The triage also offered a question on whether reporter and processor were the right finalists for core (its M6). It was not put: question 69 put both with "Leave it open", and recorder and hub had lost to reporter in answer 49.

#### Round 2, at `21119fa`

Round 2 read the changes since round 1 (the record corrections, ticket 30's note, answers 62 to 69, the two carried answers and round 1's record) and the whole ticket. Conformance: Astra, Codex session `01a24535-1219-7bd3-9f1b-f7acb350212f`. Breakage: Carbon, `agy` conversation `5883ca7b-78b9-4273-9bf5-1c3349ed3c1b`, fenced as in round 1; the copies' hashes, `git status` and `HEAD` were unchanged. Triage: a Claude Code subagent running Sonnet 5.5 (`claude-sonnet-5-5`). Both reviewers found that the specification changed only as answers 63 and 65 chose, that every "Until decided" clause kept its round 1 text, and that no added text says "because" of a comparable.

| # | Lens | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| A1 | Conformance | Question 63 left out Iceberg's reviewers' objection to boolean keys (ice-13) | Valid in part: omitted, but Iceberg questioned boolean and kept it | A correction beside answer 63 |
| A2, K1 | Both | Answer 13's correction and question 63 overstated pb-4 on timestamp, quoted research 21's paraphrase as pb-4, dropped "read from the code, not run", and gave a cost resting on open questions on same_key that do not exist | Valid; medium rather than the high Carbon suggested | Corrections beside answers 13 and 63. Not put again, by the triager's and the agent's judgment: the facts corrected do not reverse the reason given for "All five may", that every comparable listing key types allows boolean, and the false cost overstated a cost rather than hiding one |
| A3 | Conformance | The description of "Stays removed" in question 67 stated no cost | Valid | A correction beside answer 67 |
| A4, K6 | Both | The opening of the answers still said every preview was recorded verbatim; this section said round 1 ran after "the answers above" and called `origin/main` stale | Valid | The three sentences corrected |
| K2 | Breakage | Question 66 left out sqlite3 and the conflict with NeverFailsNeverBlocks, and "does not check it" forecloses a refusal by PyO3 | Valid in part: question 35 had put both facts, and the foreclosure is not established | A correction beside answer 66 |
| K3 | Breakage | "Each is counted once" in the comment over Writing and `EveryWriteIsCountedOnce` contradict open question 37 | Invalid: counting such a write is open question 37's own interim, and the guarantee already points to it | None |
| K4 | Breakage | Answer 2's correction and question 62 left out Paimon and narrowed DuckDB | Valid, low: both point the way the answer went | A correction beside answer 62 |
| K5 | Breakage | Set e: APIRouter misdescribed, subscriber's PyPI project left out, "questions 58 to 60" wrong, row A13's third cell cut short | Valid in part | Four record corrections in set e |

Round 2 was the last of the two rounds, so its corrections were read by no reviewer.

### What changed

- `docs/specs/transect-client.allium`: open question 20 is narrowed to what makes a declaration valid, with what answers 4 to 21 and 63 settled; a table's key is a set; every table belongs to exactly one namespace, which its declaration names, and open question 10 is removed; the comment over `surface Declaring` says third-party libraries are expected to declare tables, and its `@guidance` no longer gives a reason of a comparable; open question 36 is added; `SharedHandle` gives way to `@guarantee OneThreadOrTaskPerHandle`, and open question 27 is narrowed to how the Rust client holds a caller to it; open question 37 is added, with pointers to it from `NeverFailsNeverBlocks`, the comment over `ClientHandle`, the comment over Writing and `EveryWriteIsCountedOnce`; core is renamed reporter, and open question 18 is removed. The module still carries 30 open questions, so `docs/how-to/work-with-the-specs.md` is unchanged.
- `docs/project/glossary.md`: confluence, establish and reporter are final; the provisional mark is removed.
- `.scratch/client-spec/CONTEXT.md`: the maintainer's answer on who declares tables, scenario 3's "production reporter", a dated note on namespaces, a dated note on the two parts of the failure posture no longer delegated, and rows for research files 32 and 33.
- `.scratch/client-spec/REVIEW.md`: tickets 26, 32 and 33 are named.
- Ticket 08 and ticket 30 each gain a dated note; ticket 30's research file is unchanged.
- Ticket 32 is new, from the maintainer's note with answer 26; ticket 33 is new, from answer 29, narrowed by answer 38.
- `.scratch/prototype-confluence/`: core is renamed reporter throughout, by answer 49 and the maintainer's request.

No code, type, trait, dependency or decision record is added.

### Open points

- Open question 37 settles only that the Python client raises for a write through a closed handle. Which exception, whether the write is still counted and what the Rust client does are open, and the rules do not model the raise: until decided, such a write is discarded and counted in both clients. The register entry on how the client reports its own failures stays open.
- Answers 29 and 30 were given while open question 27 was left open; answers 38 and 39 replace them, and they stay above as the record.
- The baseline `just check` went green after `just install-tools` (answer 3) while this hand-back already held uncommitted answers, so it was not run on a wholly untouched worktree.
- Round 1's first triage, on Fable 5.2, stopped at a rate limit; the triage was run again on Sonnet 5.5.

- Round 2's corrections to questions 62, 63 and 66 were recorded and not put back to the maintainer. That was the triager's judgment and the agent's, not a rule the maintainer gave: answer 69 asked only that the two names not be put again. Question 63 is the closest call. Its answer changed the specification, so that boolean, bytes and timestamp may form a key, after a question whose cost line was false and which left out ice-13 and that Protocol Buffers has no timestamp key. The maintainer may ask for it to be put again.
- Each answer records the description and preview of the option chosen and only the names of the others, so neither reviewer could check what the options not chosen said.
- Three boxes above stay unticked. The first: several questions were put with evidence that was incomplete or wrong, and question 61 lacked "Leave it open"; the corrections beside answers 2, 13, 35, 62, 63, 66 and 67 and in set e say which, and the questions that could turn on them were put again. The second: answer 26's previews were not kept, and question 69 had none chosen. The fifth: the maintainer left the rule's readings to the agent (answers 43 and 45), and logger factory's removal under one of them was not shown before names were put; question 67 put it later.
- Dates in this hand-back are the maintainer's local date (Pacific). Ticket 30's note is dated in UTC, as that ticket's own dates are.

### Gates

At `0062972`, the commit that recorded round 2:

```text
$ just check-specs
allium check: 1 specifications, no diagnostics and no findings.
$ just analyse-specs
allium analyse: 1 specifications, no diagnostics and no findings.
$ just check-docs
Validated 26 pages and 28 canonical topics.
$ just check
...
All checks passed and the worktree is unchanged.
```

The commits after it change only this ticket and the date of ticket 30's note.
