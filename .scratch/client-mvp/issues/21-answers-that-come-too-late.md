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
- [ ] A delete still running at the shutdown limit has its rows counted then, where a finished delete would have counted them: an own file's as `lost_after_store`, a swept file's as `swept_rows_lost` with its warning. Two files count nothing then: one this run had confirmed, which loses nothing, and one it had found unreadable, whose rows were counted when it was found. A refused file, and a file going at a disk limit, are counted. If the delete finishes later the file is gone, nothing more is counted, and a confirmed file's rows are not purged. If it fails the file stays, and its rows may still be delivered although they were counted.
- [ ] A claim with work left behind is kept until that work has stopped. A swept file's counting open is such work: if it is still running at the shutdown limit, no delete follows it, nothing is counted, and its claim is kept until it stops. The rig drives this with a store whose open does not return.
- [ ] Each of the eight rules is driven in the core's test rig, and the invariants hold after every step.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- 'Late' means the claim is still held and its process alive, but its run has ended or passed the shutdown limit.
- A swept file whose delete will lose rows is opened first to count them, and the rules give that opening no slot: neither `opening_file` nor `deleting_file` is set while it runs. Two things the specification asks then follow from the rules as they are: at the shutdown limit nothing is counted, and no delete begins. The third does not: `ReleaseClaim` would let the claim go while the open is still running. The prose above `BeginDeletingFile` says the claim is held until the open stops. It is Derived, and ticket 41's hand-back lists it to be followed: build it. The client must know that a counting open is in progress; how it knows is the build's. Name the gap in the hand-back, and leave the specification as it is.

**Out of scope:**

- Anything a killed process leaves: that is sweeping.
