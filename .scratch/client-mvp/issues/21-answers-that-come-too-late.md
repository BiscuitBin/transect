# 21: Answers that come too late

**Status:** ready-for-agent

**Blocked by:** ticket 15, The shutdown limit cuts a run off; ticket 16, The receiver misbehaves; ticket 19, A file that cannot be opened; ticket 20, Disk limits

**External precondition:** None beyond its blockers.

**Slice:** 6, A full queue and a hard stop.

**What to build:** A push, an opening or a delete still in progress when a run is cut off is left to finish. Its answer frees the claim and changes no count and no log, and a delete still running at the limit has its rows counted then.

**The risk its slice retires:** Every 'late' answer is a rule. Most can only be reached in the rig.

**Rules of the specification it builds:**

- Pushing (`core.push`): `IgnoreLateConfirmation`, `IgnoreLateRefusal`, `IgnoreLatePushFailure`
- Leftover files (`core.leftover`): `IgnoreLateOpenSuccess`, `IgnoreLateUnreadable`
- Deleting and the disk limits (`core.delete`): `IgnoreLateDelete`, `IgnoreLateDeleteFailure`, `CountStuckDelete`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- `plan/plan.json`: `core.push`, `core.leftover`, `core.delete`.

**Acceptance criteria:**

- [ ] A confirmation, a refusal or a failure that arrives after its run stopped working frees the claim's slot and moves the process's retry wait as it would have, and changes nothing else: no count, no warning, no delete.
- [ ] An opening that finishes or fails late frees the slot only.
- [ ] A delete still running at the shutdown limit has its rows counted then: an own file's as `lost_after_store`, a swept file's as `swept_rows_lost`. If it finishes later the file is gone and nothing more is counted; if it fails the file stays.
- [ ] A claim with work left behind is kept until that work has stopped.
- [ ] Each of the eight rules is driven in the core's test rig, and the invariants hold after every step.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- 'Late' means the claim is still held and its process alive, but its run has ended or passed the shutdown limit.
- The specification's rules give a counting open before a swept delete no slot of its own. Build what the rules say, and name the gap in the hand-back.

**Out of scope:**

- Anything a killed process leaves: that is sweeping.
