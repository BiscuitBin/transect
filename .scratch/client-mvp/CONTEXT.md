# Building the MVP: shared context for the plan and its tickets

Read this before you work on anything in this folder. It holds what the plan for building the client's MVP rests on: the maintainer's request and answers word for word, the rules the planning keeps to, and where each piece of the plan lives.

[Decision 0013](../../docs/decisions/0013-client-mvp.md) says what the MVP is. This folder says how it is built and in what order. Nothing here adopts a behaviour or changes decision 0013. Where the two differ, decision 0013 wins.

## Where things stand

- **Decision 0013 is approved and not yet on main.** The maintainer approved it on 2026-12-18 UTC (2026-12-17, US Pacific). Ticket 42's hand-back records the approval.
- **The approved text** is the one in commit `a42de38`, the tip of `ticket/42-draft-the-mvp-decision-record`: decision 0013 with SHA-256 `a0c84c6208959d5928f6edc19bb9460c998ed4a630282b48c23a17778b3bb8eb`, and `AGENTS.md` with SHA-256 `fa261efeb1fcf3692b605dd495e70987b864536e35a7c58f87ba6073b32a360e`. This branch, `plan/client-mvp-build`, is cut from that commit. It adds two things to `AGENTS.md`, so that file's hash differs here: a line in the project map for this folder, and `just py-pyright` among the recipes for a Python change. Decision 0013 changes only by the maintainer's decision.
- **A departure, named.** Ticket 42 says that planning stays blocked until decision 0013 is approved and merged to main. The maintainer asked for the planning now, in the message below. That lifts the block for planning only. **Product code still waits for the merge.** Nothing in this folder is product code.

## What the maintainer asked for

Typed on 2026-12-18 at 01:34 UTC (2026-12-17, US Pacific), after the maintainer was shown decision 0013 as a visual report. The whole message:

> Before doing making anymore changes commit our existing changes.
>
> Overall, the MVP plan that was presented to me in that artifact is approved and makes sense.
> I would like to think through and discuss the exact implementation plan and order a little bit more.
>
> 1. For the python client/interface I would like to fully stub it out ahead of time so that we can confirm that we have the same vision and so that we can more easily verify the rust bits once they are done and available (I'm a python SWE).
> 2. I would like to break down libtransect into its primary components/interfaces, then break those down into their constituent components and interfaces.  The goal here is to have confidence about each individual component, make sure that they're broken down into reviewable, understandable bits that have well-defined and well-factored responsibilities.
>   1. As you are doing this consider what are some common generic shapes within the implementation (e.g. queues, maps, etc.) that can be considered independently.
> 3. ^ review the components and consder what existing packages, crates, OS features, etc. that we can leverage so that we are only building things that we need to build and leaning on well tested/used code/software when and where possible (making tweaks to our requirements were needed / acceptable).
> 4. Ensure that we are making affective use of the duckdb/other components and their features so as to minimize the amount of stuff we need to build / test (where advantageous).
> 5. Borrowing from The Pragmatic Programmer book's concept of "Tracer Bullets" consider what end-to-end vertical slices we can build so that we can test/verify/course-correct sooner. These vertical slices do not need to span from rust to python (though that can be nice).
>
> you can ask me questions to ensure we are aligned on the goal and desired outcomes.

The second line is the approval of decision 0013. The five numbered points are the request this folder answers.

### The four answers

One dialog, answered on 2026-12-18 at 01:44 UTC. "(Recommended)" is part of the label the maintainer was shown. Two answers were typed, and are given as typed.

**Python stub.** For the Python client, how much should I write before any Rust exists? Decision 0013 already asks for the whole public API as a type stub that you approve first.

- Answer: "Stub, scenes and tests (Recommended)"
- The option's description: The full stub, three or four short example programs that use it the way the first application would (parent, task, tests with the fake reporter), and pytest tests written against it. The Rust work is then done when those tests pass. Most to read, but it shows the API in use, which a stub alone does not.

**pyright.** The stub must pass both mypy and pyright, and you asked ticket 38 to verify that typed keys and tenants infer well in both. pyright is not installed in this repository. How should I check the stub proposal?

- Answer: "Option 3, add pyright now. lets also test against astral's `ty` type checker."
- Option 3 was "Add pyright to the repo now": Pin it in pixi with its recipe as part of this work. That is a tooling change made before decision 0013 is merged, and it needs `just lock`, which reaches the network.
- `ty` was in no option. The maintainer added it.

**Web access.** To find crates, OS features and DuckDB features we can lean on, I need to read current documentation. So far I have had no web access in this worktree. What may I use?

- Answer: "Option 1. Have `agy` Neon perform the initial  wide sweeping searches for you. You can spin up more than one remote session of antigravity (`agy`), or you can optionally have one session make use of a swarm."
- Option 1 was "Read-only web for me and reviewers (Recommended)": I read docs.rs, crates.io, DuckDB's documentation and source, and Astra and Neon do the same when they review. Nothing posts, files or signs in, and nothing about this project goes in a request. Each claim is labelled read or measured.
- The remote sessions of `agy` were in no option. The maintainer added them.

**Planning home.** Where should the implementation planning live while we discuss it? Ticket 42 puts the build plan out of scope, so I would keep it apart from the decision record's branch content.

- Answer: "New ticket folder, new branch (Recommended)"
- The option's description: A folder `.scratch/client-mvp/` with its own CONTEXT.md, committed on a new branch stacked on this one, so ticket 42's branch can merge alone. You get a visual report to discuss; what we agree becomes build tickets there, one per slice.

### What the answers changed in the plan

- **Three type checkers.** pyright joins the repository's tools now, before decision 0013 is on main, with its own recipe. `ty` is checked too. Whether `ty` becomes a gate is the maintainer's to decide: until then its result is reported and fails nothing.
- **Wide searches go to remote `agy` sessions** with Neon, each with a written brief and one output file under `research/`. The planning session follows leads itself, read-only, and checks each claim it uses.
- **This folder and this branch.** Ticket 42's branch can merge without the plan.

## The rules the planning keeps to

- **No product code.** Not in the crates, not in the Python package, not in `_transectpy.pyi`. The API proposal under `api/` is a proposal: nothing imports it, and no gate compares it with the built module.
- **A requirement tweak is never an edit.** The maintainer allowed "making tweaks to our requirements were needed / acceptable". Inside decision 0013's "Left to the build", and inside its rule for Derived statements, the plan chooses and says so. Anything that touches an adopted rule or one of the maintainer's answers is a named proposal, put in a dialog: what changes, what it saves, what it costs.
- **Every technical claim is labelled measured or read,** with its source. A claim about another system gives its authors' stated reason, and says whether it fits here. `.scratch/client-spec/CONTEXT.md`, "Citing a comparable", is the rule.
- **Decisions go to the maintainer in a dialog,** after a visual report. The maintainer is a Python engineer and a visual reader: a report shows diagrams and code in use before prose.
- **Nothing leaves the worktree** without the maintainer's authorisation for that action: no push, pull request, tag or merge.
- **An open question stays open.** Where decision 0013 adopts an "Until decided" behaviour, the plan builds that behaviour and does not treat it as the answer.

## What is in this folder

| Path | Holds |
| --- | --- |
| `CONTEXT.md` | This file. |
| `api/` | The Python API proposal that decision 0013, "Names", asks for: the stub of the whole public surface, scenes that use it as the first application would, and tests written against it. Checked by mypy, pyright and `ty`. |
| `research/` | One file for each research sweep, and what the planning session checked itself. |
| `issues/` | The build tickets, one for each slice, once the maintainer has agreed the plan. A build ticket delivers product code inside decision 0013 and nothing outside it. |

## What the plan reuses

- The measurements of tickets 34 and 45, under `.scratch/client-spec/research/`. They are not run again.
- The hand-backs of tickets 38 to 43 and 45, which decision 0013 adopts by reference. The record's own rule says how to read them: the specification wins over a hand-back, and between two hand-backs the later one wins. They were answered in this order: 38, 39, 40, 43, 45, 41, 42.
- `.scratch/prototype-confluence/transectpy_sketch.py`, for the shape of the Python API only. Its strawman answers are not decisions.
