# Prototype: configuring and establishing a confluence

A throwaway Python sketch of the client's surface, kept for the record and
for later reference. Nothing builds, imports, tests or maintains it. It
answers one question: how a Python application would configure a confluence,
establish it with a reporter, and get a client, if that code should not know or
care whether it runs against the production reporter or the fake one.

## What it claims

These parts are what the sketch explored, and the only parts reviewed as one:

- **Configuration.** `Config` and `Confluence(config)`. Config stays on the
  confluence and is the same for production and tests.
- **Establishing.** One `Confluence.establish(reporter)`, where the reporter is
  `Production(location)` or `Fake()`. Both implement an open `Reporter` protocol
  that the confluence calls without asking which it has. This covers the
  protocol's methods, who raises each refusal, how a run ends, and the
  reuse rule: either reporter may serve one run after another.
- **Getting a client.** `Confluence.get_client()`, the handle's lifetime,
  and how a write is split between the confluence (the checks every reporter
  shares) and the reporter (what only it knows).

`transectpy_sketch.py` is the contract. The three `scene_*.py` files show
it in use: a web service, a worker whose `main(reporter)` never names a reporter,
and the application's own tests against `Fake()`.

## What it does not claim

Everything else is background, present only so the scenes read naturally.
It makes no claim and was not reviewed. That covers declarations and the
column mapping, write outcomes beyond the confluence/reporter split,
diagnostics fields, logging and hand-over. Where the background disagrees
with the specification, the specification wins.

The row API is outside the scope as well. D7 below records an open issue
in it.

One claimed part leans on background: the loss sink a reporter reports
through promises never to block or raise in the reporter's thread, but it
logs, and how a log record reaches the host's handlers without blocking
is logging, which is not claimed. That promise is unresolved here.

## Where its claims end

- **It is kept by exception.** `AGENTS.md` says a design is proposed only
  in the specification under `docs/specs/`, and that nothing else should
  choose, sketch or imply one. This folder is kept by the maintainer's
  explicit exception to that rule, made on 2026-12-01, as a record. It
  proposes nothing. What the maintainer took from it goes into the
  specification through ticket 25.
- **It is not adopted.** The glossary, the stub, the crates and
  `docs/project/open-decisions.md` are unchanged by it, and it changes the
  specification (`docs/specs/transect-client.allium`) only through
  ticket 25. It closes no
  open question, and it authorises no code.
- **A `STRAWMAN (Q<n>)` mark** is a concrete guess at an open question,
  there to react to. It is not an answer. The strawman index in the module
  docstring lists each one and how it relates to the specification's
  interim position.
- **A `DIVERGES (D<n>)` mark** is a place the sketch departs from the
  specification as it stood when the sketch was written. The divergence
  index lists D1 to D7. On 2026-12-01 the maintainer first marked D1, D2,
  D4, D5 and D6 to be carried into the specification, then, after advice
  from Astra on Codex, decided what it takes: one establish event that
  takes the reporter (D1, with `Run.location` kept), one more guard on the
  production establish rule (D3, with no refusal reason or order named),
  and an open question on whether a host may supply a reporter of its own
  (D2, with the set of reporters kept closed). D4, D5 and D6 are not carried:
  they are the structure of this binding. D7 is left open. Ticket 25 under
  `.scratch/client-spec/issues/` carries those decisions; the
  specification, not this folder, says what was taken.
- **It is not runnable.** Every body is `...`, and nothing here has been
  type-checked or executed. Python only compiled it, which checks syntax.

## Decisions taken while it was written

All of these are the maintainer's, made on 2026-12-01. Each is recorded in
the sketch where it lands.

- One `establish(reporter)`, with `Production(location)` and `Fake()` behind an
  open `Reporter` protocol. The protocol is public, but the two built-in reporters
  are its only supported implementations.
- Config stays on `Confluence(config)`, so production and tests differ
  only in the reporter.
- The fake's records live on the `Fake`. Either reporter may serve one run
  after another, and a `Fake` keeps only its latest run's writes.
- `establish` refuses a nested establish and an inherited confluence for
  every reporter. The production reporter refuses a forked child, a claimed
  location and unready storage (D3, split on Gemini 4 Neon's advice).
- A reporter reports losses only it can see through a sink the confluence
  gives it, so the confluence alone writes the host log.
- `discarded_writer_stopped` (Q30) is returned by the reporter, so it comes
  after the invalid and oversize checks.
- D7: the client should not raise for a missing or unknown row field, but
  the row constructor should not be made lenient either. The type checker
  should be enough, or the real client should take rows a type checker
  checks but that never fail at runtime, such as typed dictionaries.

## Reviews

- Gemini 4 Neon (`agy`, read-only) advised on where the fork refusals
  belong (D3) and on reusing a reporter.
- A fresh Claude Code subagent on Claude Opus 5.5 reviewed the sketch
  against the specification. Its findings were checked against the
  specification and fixed.
- An adversarial review of the whole prototype ran before it was
  committed. Gemini 4 Neon was asked first, but headless `agy` refused
  the shell commands it wanted, three times, and produced nothing. On the
  maintainer's choice the review ran instead on Codex with `gpt-6-astra`,
  in a read-only sandbox. The commit that adds this folder lists its seven
  findings and what became of each.

The prompts and the raw reviews were kept under `ai_tmp/`, which is not
committed.
