"""Check that the API proposal covers the specification's ten surfaces, and nothing is unplaced.

Run from the repository root: ``python -I .scratch/client-mvp/api/check_surface.py``.

It reads ``docs/specs/transect-client.allium`` and the stub beside this file, and fails if:

- a call a surface provides, a field it exposes, a setting, or a field of a settings value
  has no place below: a name in the stub, or a stated reason why it is not public;
- a place names something the stub does not have;
- a fixed set of values in the stub differs from the specification's enum;
- a name the stub exports is reached by no place and is not on the short list of names
  that only Python needs.

It is a check on the proposal, not product code.
"""

import ast
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SPEC = (ROOT / "docs/specs/transect-client.allium").read_text()
STUB = ast.parse((Path(__file__).parent / "transectpy/__init__.pyi").read_text())

# -- where each thing in the specification lives in the stub -----------------------------
# "Class.name" is an attribute, a method or a parameter of the class's ``__init__``.
# "Class.method(param)" is a parameter of that method. "-" starts a reason for no place.

NOT_PYTHON = {
    "Storing.provides": "- the data writer's own steps; nothing a host calls",
    "FileMaintenance.provides": "- the run's own work after storing; nothing a host calls",
    "HandOver.provides": "- the receiver's three answers, over HTTP",
    "HandOver.exposes": "- what a pushed file carries: the layout of ticket 45, not the Python API",
}

SETTINGS = [
    "queue_capacity", "queue_byte_limit", "max_row_size", "file_max_age", "file_max_size",
    "sweep_interval", "push_timeout", "retry_initial_wait", "retry_max_wait",
    "shutdown_timeout", "run_disk_limit", "root_disk_limit",
]  # fmt: skip

PLACES: dict[str, str] = {
    # Declaring
    "Declaring.provides.DeveloperCreatesConfluence": "Confluence.__init__(config)",
    **{f"Declaring.provides.DeveloperCreatesConfluence.{s}": f"Config.{s}" for s in SETTINGS},
    "Declaring.provides.DeveloperCreatesConfluence.developer": "- the caller",
    "Declaring.provides.DeveloperDeclaresTable": "Confluence.time_series",
    "Declaring.provides.DeveloperDeclaresTable.developer": "- the caller",
    "Declaring.provides.DeveloperDeclaresTable.confluence": "Confluence.keyed_state",
    "Declaring.provides.DeveloperDeclaresTable.definition": "- see TableDefinition below",
    "TableDefinition.namespace": "Confluence.time_series(namespace)",
    "TableDefinition.name": "Confluence.time_series(name)",
    "TableDefinition.component": "Confluence.time_series(component)",
    "TableDefinition.kind": "- the method called: time_series or keyed_state; no method declares snapshot_state",
    "TableDefinition.tenant_scope": "Confluence.time_series(tenant)",
    "TableDefinition.tenant_levels": "Confluence.keyed_state(tenant)",
    "TableDefinition.columns": "Confluence.time_series(row)",
    "TableDefinition.key": "Confluence.keyed_state(key)",
    "Component.name": "Component.name",
    "Component.version": "Component.version",
    # Establishing
    "Establishing.provides.HostEstablishesProduction": "Confluence.establish(reporter)",
    "Establishing.provides.HostEstablishesProduction.host": "- the caller",
    "Establishing.provides.HostEstablishesProduction.confluence": "Confluence.establish",
    "Establishing.provides.HostEstablishesProduction.root": "Production.__init__(root)",
    "Establishing.provides.HostEstablishesProduction.endpoint": "Production.__init__(endpoint)",
    "Establishing.provides.HostEstablishesProduction.producer": "Production.__init__(producer)",
    "Establishing.provides.HostEstablishesProduction.sweep": "Production.__init__(sweep)",
    "Establishing.provides.HostEstablishesProduction.final_push": "Production.__init__(final_push)",
    "Establishing.provides.HostEstablishesFake": "Fake.__init__",
    "Establishing.provides.HostEstablishesFake.host": "- the caller",
    "Establishing.provides.HostEstablishesFake.confluence": "Confluence.establish",
    "Establishing.provides.HostEndsEstablish": "- the end of the `with` block that Confluence.establish gives",
    "Establishing.provides.HostEndsEstablish.host": "- the caller",
    "Establishing.provides.HostEndsEstablish.run": "Run.id",
    "Establishing.provides.HostForks": "- the operating system's fork; there is nothing to call",
    "Establishing.provides.HostForks.host": "- the caller",
    "Establishing.provides.HostForks.confluence": "- the copy the child inherits",
    "Establishing.provides.HostForks.child": "- the forked process",
    "ProducerSettings.service": "Producer.service",
    "ProducerSettings.host_mode": "Producer.host",
    "ProducerSettings.host_override": "Producer.host",
    "ProducerSettings.process": "Producer.process",
    "ProducerSettings.include_pid": "Producer.include_pid",
    "ProducerSettings.parent_run_id": "Producer.parent_run_id",
    # Writing
    "Writing.provides.ApplicationOpensHandle": "Confluence.get_client",
    "Writing.provides.ApplicationOpensHandle.app": "- the caller",
    "Writing.provides.ApplicationOpensHandle.confluence": "Confluence.get_client",
    # The tenant is what `get_client` takes after a scope: the scope carries that signature.
    "Writing.provides.ApplicationOpensHandle.tenant": "Scope._transect_open(tenant)",
    "Writing.provides.ApplicationClosesHandle": "Client.__exit__",
    "Writing.provides.ApplicationClosesHandle.app": "- the caller",
    "Writing.provides.ApplicationClosesHandle.handle": "Client.__enter__",
    "Writing.provides.ApplicationWrites": "Client.write",
    "Writing.provides.ApplicationWrites.app": "- the caller",
    "Writing.provides.ApplicationWrites.handle": "Client.write",
    "Writing.provides.ApplicationWrites.table": "Client.write(table)",
    "Writing.provides.ApplicationWrites.values": "Table._transect_write(row)",
    "Writing.provides.ApplicationWrites.tenant": "Table._transect_write(tenant)",
    # Diagnostics
    **{
        f"Diagnostics.exposes.confluence.{c}": f"Diagnostics.{c}"
        for c in ("discarded_not_established", "discarded_closing", "discarded_client_closed", "discarded_foreign_table")
    },
    # RunDiagnostics
    **{
        f"RunDiagnostics.exposes.run.{f}": f"RunDiagnostics.{f}"
        for f in (
            "id", "last_position", "stored_position", "confirmed_position", "oldest_queued_age",
            "last_store_at", "last_push_at", "push_status", "push_failures", "queued_now",
            "queued_bytes", "local_database_size", "unreadable_databases", "swept_rows_lost",
        )
    },  # fmt: skip
    "RunDiagnostics.exposes.run.confluence.queue_capacity": "RunDiagnostics.queue_capacity",
    "RunDiagnostics.exposes.run.confluence.queue_byte_limit": "RunDiagnostics.queue_byte_limit",
    "RunDiagnostics.exposes.run.data_writer.status": "RunDiagnostics.data_writer_status",
    **{
        f"RunDiagnostics.exposes.run.counters.c.{f}": f"TableDiagnostics.{f}"
        for f in (
            "accepted", "stored", "unattributed", "tenant_dropped", "rejected_queue_full",
            "rejected_oversize", "rejected_invalid", "discarded_writer_stopped", "lost_store_failed",
            "lost_shutdown", "lost_evicted", "lost_after_store", "purged", "queued_now",
        )
    },  # fmt: skip
    # HostLog
    "HostLog.exposes.run.table_logs.record.counters.table.definition.namespace": "TableFailureLog.transect_namespace",
    "HostLog.exposes.run.table_logs.record.counters.table.definition.name": "TableFailureLog.transect_table",
    "HostLog.exposes.run.table_logs.record.kind": "TableFailureLog.transect_kind",
    "HostLog.exposes.run.table_logs.record.phase": "TableFailureLog.transect_phase",
    "HostLog.exposes.run.table_logs.record.count": "TableFailureLog.transect_count",
    "HostLog.exposes.run.swept_file_warnings.warning.source_run_id": "SweptFileLog.transect_source_run_id",
    "HostLog.exposes.run.swept_file_warnings.warning.tables": "SweptFileLog.transect_tables",
    "HostLog.exposes.run.swept_file_warnings.warning.rows_lost": "SweptFileLog.transect_rows_lost",
    "HostLog.exposes.run.unreadable_file_warnings.warning.source_run_id": "UnreadableFileLog.transect_source_run_id",
    "HostLog.exposes.run.unreadable_file_warnings.warning.file.sequence": "UnreadableFileLog.transect_file_number",
    "HostLog.exposes.run.unreadable_file_warnings.warning.reason": "UnreadableFileLog.transect_reason",
    "HostLog.exposes.run.failed_delete_warnings.warning.phase": "FailedDeleteLog.transect_phase",
    "HostLog.exposes.run.failed_delete_warnings.warning.count": "FailedDeleteLog.transect_count",
    "HostLog.exposes.run.failed_push_warnings.warning.phase": "FailedPushLog.transect_phase",
    "HostLog.exposes.run.failed_push_warnings.warning.count": "FailedPushLog.transect_count",
    "HostLog.exposes.run.refused_file_warnings.warning.source_run_id": "RefusedFileLog.transect_source_run_id",
    "HostLog.exposes.run.refused_file_warnings.warning.file.sequence": "RefusedFileLog.transect_file_number",
    "HostLog.exposes.run.refused_file_warnings.warning.reason": "RefusedFileLog.transect_reason",
    # FakeReporterRecords
    "FakeReporterRecords.exposes.run.recorded_writes.write.table.definition.namespace": "RecordedWrite.namespace",
    "FakeReporterRecords.exposes.run.recorded_writes.write.table.definition.name": "RecordedWrite.name",
    "FakeReporterRecords.exposes.run.recorded_writes.write.table.definition.component": "RecordedWrite.component",
    "FakeReporterRecords.exposes.run.recorded_writes.write.values": "RecordedWrite.values",
    "FakeReporterRecords.exposes.run.recorded_writes.write.outcome": "RecordedWrite.outcome",
    "FakeReporterRecords.exposes.run.recorded_writes.write.attribution": "RecordedWrite.attribution",
    "FakeReporterRecords.exposes.run.recorded_writes.write.tenant": "RecordedWrite.tenant",
    "FakeReporterRecords.exposes.run.recorded_writes.write.tenant_dropped": "RecordedWrite.tenant_dropped",
}

# The stub's fixed sets of values, and the enum or status field each must equal.
ENUMS = {
    "WriteOutcome": "enum WriteOutcome",
    "Attribution": "enum Attribution",
    "FailureKind": "enum FailureKind",
    "PushStatus": "enum PushStatus",
    "WriterStatus": "status DataWriter",
    "LogPhase": "phase LogRecord",
}

# Names the stub exports that no surface item reaches, each with its reason.
PYTHON_ONLY = {
    "__version__": "the scaffold's own; decision 0006",
    "Json": "the annotation that declares a json column",
    "DETECT": "how a host says 'not given' for Producer.host",
    "LOGGER_NAME": "the logger's name; StandardFacade asks for one and names none",
    "DeclarationError": "Declaring.LoudFailure: an exception in Python",
    "EstablishError": "Establishing.LoudFailure: an exception in Python",
    "ClientClosedError": "NeverFailsNeverBlocks: its one exception; the name is final",
    "FakeRun": "the run a fake reporter gives: where FakeReporterRecords is read",
    "Table": "what a time series declaration gives back",
    "KeyedTable": "what a keyed state declaration gives back",
}


def spec_items() -> list[str]:
    """Every call a surface provides with its parameters, and every field it exposes."""
    items: list[str] = []
    for surface in re.finditer(r"^surface (\w+) \{\n(.*?)^\}", SPEC, re.S | re.M):
        name = surface.group(1)
        code = [line for line in surface.group(2).split("\n") if not line.strip().startswith("--")]
        section, loops, joined = "", [], ""
        for line in code:
            text = line.strip()
            if text in ("provides:", "exposes:"):
                section, loops, joined = text[:-1], [], ""
            elif text.startswith(("@", "facing", "context", "let", "related:")) or not text:
                if text.startswith(("@", "related:")):
                    section = ""
            elif section == "provides":
                joined += " " + text
                if joined.count("(") == joined.count(")"):
                    for call in re.finditer(r"(\w+)\(([^)]*)\)", joined):
                        items.append(f"{name}.provides.{call.group(1)}")
                        items += [f"{name}.provides.{call.group(1)}.{p.strip().rstrip('?')}" for p in call.group(2).split(",")]
                    joined = ""
            elif section == "exposes":
                indent = len(line) - len(line.lstrip())
                loops = [(i, over) for i, over in loops if i < indent]
                loop = re.match(r"for (\w+) in ([\w.]+)", text)
                if loop:
                    loops.append((indent, loop.group(2)))
                else:
                    field = text.split(" when ")[0]
                    items.append(".".join([name, "exposes", *(over for _, over in loops), field]))
    for value in ("TableDefinition", "ProducerSettings", "Component"):
        body = re.search(rf"^value {value} \{{\n(.*?)\n\n", SPEC, re.S | re.M)
        assert body, value
        items += [f"{value}.{m.group(1)}" for m in re.finditer(r"^    (\w+): ", body.group(1), re.M)]
    return items


def stub_names() -> tuple[dict[str, set[str]], dict[str, set[str]], set[str]]:
    """Each class's members and parameters, each Literal alias's values, and ``__all__``."""
    members: dict[str, set[str]] = {}
    literals: dict[str, set[str]] = {}
    exported: set[str] = set()
    for node in STUB.body:
        if isinstance(node, ast.ClassDef):
            names = members.setdefault(node.name, set())
            for item in node.body:
                if isinstance(item, ast.AnnAssign) and isinstance(item.target, ast.Name):
                    names.add(item.target.id)
                elif isinstance(item, ast.FunctionDef):
                    names.add(item.name)
                    args = item.args
                    params = {a.arg for a in [*args.posonlyargs, *args.args, *args.kwonlyargs]} - {"self"}
                    names |= {f"{item.name}({p})" for p in params}
                    if item.name == "__init__":
                        names |= params
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.value is not None:
            values = {c.value for c in ast.walk(node.value) if isinstance(c, ast.Constant) and isinstance(c.value, str)}
            if "Literal" in ast.unparse(node.value):
                literals[node.target.id] = values
        elif isinstance(node, ast.Assign) and ast.unparse(node.targets[0]) == "__all__":
            exported = {c.value for c in ast.walk(node.value) if isinstance(c, ast.Constant)}
    return members, literals, exported


def spec_values(what: str) -> set[str]:
    kind, name = what.split()
    if kind == "enum":
        body = re.search(rf"^enum {name} \{{(.*?)\}}", SPEC, re.S | re.M)
    else:
        entity = re.search(rf"^entity {name} \{{\n(.*?)^\}}", SPEC, re.S | re.M)
        assert entity, what
        body = re.search(rf"^    {kind}: (.*)$", entity.group(1), re.M)
    assert body, what
    return set(re.findall(r"\b[a-z_]+\b", re.sub(r"--.*", "", body.group(1))))


def main() -> int:
    members, literals, exported = stub_names()
    problems: list[str] = []
    reached: set[str] = set()
    items = spec_items()
    for item in items:
        place = PLACES.get(item) or next((why for prefix, why in NOT_PYTHON.items() if item.startswith(prefix)), None)
        if place is None:
            problems.append(f"no place: {item}")
        elif not place.startswith("-"):
            owner, _, member = place.partition(".")
            reached.add(owner)
            if member not in members.get(owner, set()):
                problems.append(f"the stub has no {place} (for {item})")
    problems += [f"a place for something the specification does not have: {key}" for key in PLACES if key not in items]
    for alias, what in ENUMS.items():
        if literals.get(alias) != spec_values(what):
            problems.append(f"{alias} is {sorted(literals.get(alias, set()))}, but {what} is {sorted(spec_values(what))}")
    reached |= set(ENUMS)
    for name in sorted(exported - reached - set(PYTHON_ONLY)):
        problems.append(f"exported, reached by nothing and not on the Python-only list: {name}")
    for name in sorted(set(PYTHON_ONLY) - exported):
        problems.append(f"on the Python-only list but not exported: {name}")
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    placed = sum(1 for i in items if not (PLACES.get(i) or "-").startswith("-"))
    print(f"{len(items)} items of the specification: {placed} placed in the stub, {len(items) - placed} not public, each with its reason.")
    print(f"{len(ENUMS)} fixed sets of values equal their enums. {len(exported)} names exported, none unplaced.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
