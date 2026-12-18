"""Check that the build plan places everything decision 0013 adopts, once.

Reads the specification, decision 0013, `plan.json` beside this file and the tests of the
API proposal. Fails, naming each fault, unless:

- every adopted rule is owned by exactly one component, and built by exactly one slice;
- no component or slice names a rule the specification does not have, or one not adopted;
- every surface has a test group, and the group's file exists;
- every invariant is mapped to where it is tested and to the slice that first tests it;
- every guarantee on a surface is mapped the same way;
- every component says its job, its shape and how it is tested alone, and belongs to a part;
- every slice names the done-check cases it serves, and each of the five cases has a slice.
- every adopted rule is in exactly one ticket, and that ticket belongs to the slice that builds the
  rule; every ticket is blocked only by earlier tickets, so the tickets can be done in number order;
  every ticket but the last blocks another, so the last cannot be done with one left out;
- each ticket's file under `issues/` has the title, the blockers, the rules and the tests the plan
  gives it;
- every test of the API proposal joins the repository's tests with exactly one ticket, and that
  ticket waits for the ticket that builds each test fixture the test takes.

Run it with `just build-plan`, which also runs it with `--self-test`: that plants one fault of
each kind in a copy of the plan and fails unless every one is reported. It reaches no network.
"""

import copy
import json
import re
import sys
from collections.abc import Callable
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SPEC = (ROOT / "docs/specs/transect-client.allium").read_text()
RECORD = (ROOT / "docs/decisions/0013-client-mvp.md").read_text()
TESTS = ROOT / ".scratch/client-mvp/api/tests"
ISSUES = ROOT / ".scratch/client-mvp/issues"
DONE_CASES = {"no loss", "burst", "killed task", "receiver faults", "disk limits"}
LEVELS = {"core", "driver", "python", "processes"}


def adopted_rules() -> dict[str, str]:
    """Each adopted rule and the group decision 0013 lists it under."""
    rules: dict[str, str] = {}
    for row in re.finditer(r"^\| Rules: ([^|]+) \| (.+) \|$", RECORD, re.M):
        for name in re.findall(r"`(\w+)`", row[2]):
            rules[name] = row[1].strip()
    return rules


def spec_names(pattern: str) -> list[str]:
    return re.findall(pattern, SPEC, re.M)


def surface_guarantees() -> list[str]:
    """Each guarantee as `Surface.Guarantee`: two surfaces may share a guarantee's name."""
    found: list[str] = []
    surface = ""
    for line in SPEC.split("\n"):
        start = re.match(r"^surface (\w+) \{", line)
        if start:
            surface = start[1]
        named = re.match(r"^\s*@guarantee (\w+)", line)
        if named:
            found.append(f"{surface}.{named[1]}")
    return found


def ticket_files(plan: dict[str, object]) -> list[str]:
    """Each ticket's file against the plan: its title, its blockers and its rules."""
    problems: list[str] = []
    titles = {int(t["n"]): str(t["title"]) for t in plan["tickets"]}
    for ticket in plan["tickets"]:
        number = int(ticket["n"])
        path = ISSUES / f"{number:02d}-{ticket['slug']}.md"
        if not path.is_file():
            problems.append(f"ticket {number:02d} has no file {path.name}")
            continue
        text = path.read_text()
        if not text.startswith(f"# {number:02d}: {ticket['title']}\n"):
            problems.append(f"{path.name}: its title is not the plan's")
        blocked = re.search(r"^\*\*Blocked by:\*\* (.*)$", text, re.M)
        named = {int(n) for n in re.findall(r"ticket (\d+), ", blocked[1])} if blocked else set()
        if named != {int(b) for b in ticket["blocked_by"]}:
            problems.append(f"{path.name}: 'Blocked by' names {sorted(named)}, the plan {sorted(ticket['blocked_by'])}")
        problems += [f"{path.name}: 'Blocked by' gives ticket {n:02d} another title than the plan's" for n in sorted(named) if f"ticket {n:02d}, {titles.get(n)}" not in blocked[1]]
        section = re.search(r"^\*\*Rules of the specification it builds:\*\*(.*?)^\*\*Read first", text, re.M | re.S)
        listed = set(re.findall(r"`([A-Z]\w+)`", section[1])) if section else set()
        if listed != set(ticket["rules"]):
            problems.append(f"{path.name}: its rules differ from the plan's: {sorted(listed ^ set(ticket['rules']))}")
        joined = set(re.findall(r"^- `(test_\w+\.py::test_\w+)`$", text, re.M))
        planned = {name for name, where in plan["tests"].items() if int(where) == number}
        if joined != planned:
            problems.append(f"{path.name}: its tests differ from the plan's: {sorted(joined ^ planned)}")
    known = {f"{int(t['n']):02d}-{t['slug']}.md" for t in plan["tickets"]}
    problems += [f"a ticket file the plan does not have: {p.name}" for p in sorted(ISSUES.glob("*.md")) if p.name not in known]
    return problems


def check(plan: dict[str, object]) -> list[str]:  # noqa: C901, PLR0912, PLR0915
    problems: list[str] = []
    adopted = adopted_rules()
    in_spec = set(spec_names(r"^rule (\w+) \{"))
    surfaces = spec_names(r"^surface (\w+) \{")
    invariants = spec_names(r"^invariant (\w+) \{")
    guarantees = surface_guarantees()
    problems += [f"decision 0013 adopts a rule the specification does not have: {n}" for n in adopted if n not in in_spec]

    parts = {p["id"] for p in plan["parts"]}
    owner: dict[str, list[str]] = {}
    for comp in plan["components"]:
        cid = comp["id"]
        if comp.get("part") not in parts:
            problems.append(f"component {cid}: its part is not one of the plan's parts")
        for field in ("job", "shape", "tested_alone", "takes", "gives"):
            if not str(comp.get(field, "")).strip():
                problems.append(f"component {cid}: no {field}")
        if not comp.get("rules") and not str(comp.get("why_no_rules", "")).strip():
            problems.append(f"component {cid}: owns no rule and does not say why")
        for rule in comp.get("rules", []):
            owner.setdefault(rule, []).append(cid)
    for rule, owners in sorted(owner.items()):
        if rule not in adopted:
            problems.append(f"{owners[0]} owns {rule}, which is {'not adopted' if rule in in_spec else 'not in the specification'}")
        if len(owners) > 1:
            problems.append(f"{rule} is owned twice: {', '.join(owners)}")
    problems += [f"no component owns {rule}" for rule in adopted if rule not in owner]

    built: dict[str, list[str]] = {}
    cases: set[str] = set()
    for piece in plan["slices"]:
        sid = str(piece["id"])
        for field in ("name", "proves", "spans"):
            if not str(piece.get(field, "")).strip():
                problems.append(f"slice {sid}: no {field}")
        unknown = set(piece.get("done_cases", [])) - DONE_CASES
        problems += [f"slice {sid}: no such done-check case: {c}" for c in sorted(unknown)]
        cases |= set(piece.get("done_cases", []))
        for rule in piece.get("rules", []):
            built.setdefault(rule, []).append(sid)
            if rule not in adopted:
                problems.append(f"slice {sid} builds {rule}, which is not an adopted rule")
    problems += [f"no slice builds {rule}" for rule in adopted if rule not in built]
    problems += [f"{rule} is built by two slices: {', '.join(where)}" for rule, where in sorted(built.items()) if len(where) > 1]
    problems += [f"no slice serves the done-check case: {c}" for c in sorted(DONE_CASES - cases)]
    slice_ids = {str(piece["id"]) for piece in plan["slices"]}

    ticketed: dict[str, list[str]] = {}
    numbers: set[int] = set()
    for ticket in plan["tickets"]:
        number = int(ticket["n"])
        label = f"ticket {number:02d}"
        for field in ("title", "slug", "delivers"):
            if not str(ticket.get(field, "")).strip():
                problems.append(f"{label}: no {field}")
        if str(ticket.get("slice")) not in slice_ids:
            problems.append(f"{label}: no such slice: {ticket.get('slice')}")
        problems += [f"{label}: blocked by ticket {b:02d}, which is not an earlier ticket" for b in ticket["blocked_by"] if b not in numbers]
        numbers.add(number)
        for rule in ticket.get("rules", []):
            ticketed.setdefault(rule, []).append(label)
            if str(ticket.get("slice")) not in built.get(rule, []):
                problems.append(f"{label} has {rule}, which its slice {ticket.get('slice')} does not build")
    problems += [f"{rule} is in two tickets: {', '.join(where)}" for rule, where in sorted(ticketed.items()) if len(where) > 1]
    problems += [f"no ticket has {rule}" for rule in adopted if rule not in ticketed]
    blockers = {int(b) for ticket in plan["tickets"] for b in ticket["blocked_by"]}
    last = max(numbers, default=0)
    problems += [f"ticket {n:02d} blocks nothing, so the last ticket can be done without it" for n in sorted(numbers - blockers - {last})]
    problems += ticket_files(plan)
    written = {f"{path.name}::{name}" for path in sorted(TESTS.glob("test_*.py")) for name in re.findall(r"^def (test_\w+)\(", path.read_text(), re.M)}
    problems += [f"a test of the API proposal joins with no ticket: {name}" for name in sorted(written - set(plan["tests"]))]
    problems += [f"the plan names a test the API proposal does not have: {name}" for name in sorted(set(plan["tests"]) - written)]
    problems += [f"{name} joins with ticket {where}, which is not a ticket" for name, where in sorted(plan["tests"].items()) if int(where) not in numbers]
    problems += fixtures_built(plan)

    groups = plan["surfaces"]
    for surface in surfaces:
        group = groups.get(surface)
        if not group:
            problems.append(f"surface {surface} has no test group")
        elif not (TESTS / group).is_file():
            problems.append(f"surface {surface}: no such test file: {group}")
    problems += [f"a test group for a surface the specification does not have: {s}" for s in groups if s not in surfaces]

    for kind, names, placed in (("invariant", invariants, plan["invariants"]), ("guarantee", guarantees, plan["guarantees"])):
        for name in names:
            where = placed.get(name)
            if not where:
                problems.append(f"{kind} {name} is mapped to no test")
                continue
            if where.get("level") not in LEVELS:
                problems.append(f"{kind} {name}: level is not one of {sorted(LEVELS)}")
            if str(where.get("slice")) not in slice_ids:
                problems.append(f"{kind} {name}: no such slice: {where.get('slice')}")
            if not str(where.get("how", "")).strip():
                problems.append(f"{kind} {name}: does not say how it is tested")
        problems += [f"a test for a {kind} the specification does not have: {n}" for n in placed if n not in names]
    return problems


def fixtures_built(plan: dict[str, object]) -> list[str]:
    """Each test's ticket must be, or wait for, the ticket that builds every fixture the test takes."""
    waits: dict[int, set[int]] = {}
    for ticket in plan["tickets"]:
        number = int(ticket["n"])
        waits[number] = {number}
        for blocker in ticket["blocked_by"]:
            waits[number] |= waits.get(int(blocker), {int(blocker)})
    problems: list[str] = []
    for path in sorted(TESTS.glob("test_*.py")):
        for name, parameters in re.findall(r"^def (test_\w+)\(([^)]*)\)", path.read_text(), re.M):
            where = plan["tests"].get(f"{path.name}::{name}")
            if where is None or int(where) not in waits:
                continue
            taken = {part.split(":")[0].strip() for part in parameters.split(",")}
            for fixture, builder in sorted(plan["fixtures"].items()):
                if fixture in taken and int(builder) not in waits[int(where)]:
                    problems.append(f"{path.name}::{name} takes the fixture {fixture}, built by ticket {int(builder):02d}, which ticket {int(where):02d} does not wait for")
    return problems


def self_test(plan: dict[str, object]) -> list[str]:
    """Plant one fault of each kind in a copy of the plan; return the faults that went unreported."""

    def first(key: str, ident: object) -> dict[str, object]:
        field = "n" if key == "tickets" else "id"
        return next(item for item in plan_copy[key] if item[field] == ident)

    faults: list[tuple[str, Callable[[], object], str]] = [
        ("a rule owned by nobody", lambda: first("components", "core.push")["rules"].remove("FailPush"), "no component owns FailPush"),
        ("a rule owned twice", lambda: first("components", "core.queue")["rules"].append("AcceptRow"), "AcceptRow is owned twice"),
        ("a rule in no slice", lambda: first("slices", 3)["rules"].remove("ConfirmFile"), "no slice builds ConfirmFile"),
        ("a rule in two slices", lambda: first("slices", 4)["rules"].append("ConfirmFile"), "ConfirmFile is built by two slices"),
        ("a test whose fixture a later ticket builds", lambda: plan_copy["tests"].__setitem__("test_establishing.py::test_a_subprocess_is_not_a_forked_child", 7), "takes the fixture receiver, built by ticket 09, which ticket 07 does not wait for"),
        ("a rule that is not adopted", lambda: first("components", "core.registry")["rules"].append("DiscardWriteThroughClosedHandleInRust"), "which is not adopted"),
        ("a rule in no ticket", lambda: first("tickets", 10)["rules"].remove("ConfirmFile"), "no ticket has ConfirmFile"),
        ("a rule in two tickets", lambda: first("tickets", 11)["rules"].append("ConfirmFile"), "ConfirmFile is in two tickets"),
        ("a ticket blocked by a later one", lambda: first("tickets", 3)["blocked_by"].append(9), "which is not an earlier ticket"),
        ("a ticket that blocks nothing", lambda: [t["blocked_by"].remove(6) for t in plan_copy["tickets"] if 6 in t["blocked_by"]], "ticket 06 blocks nothing"),
        ("a ticket file that names other rules than the plan", lambda: first("tickets", 14)["rules"].append("AcceptRow"), "14-a-full-queue.md: its rules differ"),
        ("a test that joins with no ticket", lambda: plan_copy["tests"].pop("test_storing.py::test_a_file_closes_on_age"), "joins with no ticket: test_storing.py::test_a_file_closes_on_age"),
        ("a ticket file with other blockers than the plan", lambda: first("tickets", 22)["blocked_by"].append(5), "22-a-forked-host.md: 'Blocked by' names"),
        ("a surface with no test group", lambda: plan_copy["surfaces"].pop("HandOver"), "surface HandOver has no test group"),
        ("an invariant mapped to no test", lambda: plan_copy["invariants"].pop("EveryLossIsCountedOnce"), "invariant EveryLossIsCountedOnce is mapped to no test"),
        ("a guarantee mapped to no test", lambda: plan_copy["guarantees"].pop("HostLog.OnsetThenTotal"), "guarantee HostLog.OnsetThenTotal is mapped to no test"),
        ("a done-check case no slice serves", lambda: [s.__setitem__("done_cases", [c for c in s["done_cases"] if c != "burst"]) for s in plan_copy["slices"]], "no slice serves the done-check case: burst"),
        ("a component that does not say its job", lambda: first("components", "core.run").__setitem__("job", ""), "component core.run: no job"),
    ]
    missed: list[str] = []
    for name, plant, expected in faults:
        plan_copy = copy.deepcopy(plan)
        plant()
        if not any(expected in line for line in check(plan_copy)):
            missed.append(name)
    return missed


def main() -> int:
    plan = json.loads((HERE / "plan.json").read_text())
    if sys.argv[1:] == ["--self-test"]:
        missed = self_test(plan)
        if missed:
            print("\n".join(f"the self-test planted a fault that went unreported: {m}" for m in missed), file=sys.stderr)
            return 1
        print("The self-test planted 18 faults, and each was reported.")
        return 0
    problems = check(plan)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    adopted = adopted_rules()
    owning = sum(1 for c in plan["components"] if c.get("rules"))
    print(f"{len(adopted)} adopted rules, each owned by one of {owning} components and built by a slice.")
    print(f"{len(plan['surfaces'])} surfaces, {len(plan['invariants'])} invariants and {len(plan['guarantees'])} guarantees mapped to a test and a slice.")
    print(f"{len(plan['components'])} components in {len(plan['parts'])} parts; {len(plan['slices'])} slices; all five done-check cases served.")
    print(f"{len(plan['tickets'])} tickets, each rule in exactly one, each blocked only by earlier tickets.")
    print(f"{len(plan['tests'])} tests of the API proposal, each joining the repository's tests with one ticket that has its fixtures.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
