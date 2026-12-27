"""The warehouse state a location syncs after building the DuckShop 10K project, as mirror batches.

usage: synced_state.py <control.sqlite3> <plan_output capture> <out.json>
       [--built-share 1.0] [--changed-share 0.01] [--seed 20261116]
       [--dialect snowflake --database DUCKSHOP_10K --schema DEV] [--edited model:<name> ...]

The plan preview guard plans the generated project from a synced copy of a warehouse that built it.
No warehouse runs the project, so this writes what one would have recorded: a relation, a
fingerprint and two `--changed` executions per built model, an execution per seed, cursor
observations of incremental models, the source tables and a few stray relations. Each model's
fingerprint records the passed audit gate a build writes after its attached audits run.

The fingerprints and executions carry the hashes the planner computes for the project as published,
read from a `SQLBUILD_PLANNER_CAPTURE_DIR` capture of one plan of it, so an unedited model plans as
unchanged and `--changed` finds only the edits: `--changed-share` of the built models record a
definition one line older, and the models outside `--built-share` were never built. `--edited` names
those models instead, and `--dialect`, `--database` and `--schema` place the state of another
project and warehouse.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import importlib
import json
import random
import sqlite3
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any

STATE_DATABASE: str = "DUCKSHOP_10K"
DIALECT: str = "snowflake"
STATE_SCHEMA: str = "DEV"
#: The dialect whose catalog spells unquoted names in upper case.
UPPER_CASE_DIALECT: str = "snowflake"
SYNCED_AT: datetime = datetime(2026, 11, 16, 6, 0, tzinfo=UTC)
NODE_KINDS: tuple[str, ...] = ("model", "source", "seed", "udf", "table_fn")
FUNCTION_KINDS: frozenset[str] = frozenset({"udf", "table_fn"})
# The keys the planner hashes into a model's version identity; others, such as the declared
# columns and comments, change detection compares on their own.
VERSION_IDENTITY_KEYS: tuple[str, ...] = (
    "config",
    "execution_signature",
    "local_function_hashes",
    "model_name",
)
STATE_TABLES: tuple[str, ...] = (
    "_sqlbuild_fingerprints",
    "_sqlbuild_consumption",
    "_sqlbuild_observations",
    "_sqlbuild_microbatches",
    "_sqlbuild_source_freshness",
)
STRAY_RELATIONS: int = 150


@dataclass(frozen=True)
class Warehouse:
    """Where the built warehouse keeps the project's relations and state, and its dialect."""

    dialect: str = DIALECT
    database: str | None = STATE_DATABASE
    schema: str = STATE_SCHEMA

    def spelled(self, name: str) -> str:
        """`name` as the warehouse's catalog lists an unquoted name."""
        return name.upper() if self.dialect == UPPER_CASE_DIALECT else name


EXECUTIONS: int = 2
RUN_IDS: tuple[str, ...] = tuple(
    f"01a1d{index:03x}-0000-7000-8000-{index:012x}" for index in range(40)
)


def iso(moment: datetime) -> str:
    return moment.isoformat().replace("+00:00", "Z")


def digest(*parts: str) -> str:
    return hashlib.sha256("\x1f".join(parts).encode()).hexdigest()


def canonical(value: dict[str, Any]) -> str:
    """JSON with sorted keys and no spaces, as the planner hashes identity metadata."""
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def published_nodes(control: Path) -> dict[str, dict[str, Any]]:
    """Every model, source, seed and function of the current snapshot, by node key."""
    with sqlite3.connect(control) as connection:
        rows = connection.execute(
            "SELECT n.node_key, d.body FROM sqb_snapshot_nodes n "
            "JOIN sqb_current_snapshots c ON c.snapshot_id=n.snapshot_id "
            "JOIN sqb_node_definitions d ON d.node_hash=n.node_hash "
            f"WHERE n.node_kind IN ({','.join('?' * len(NODE_KINDS))})",
            NODE_KINDS,
        ).fetchall()
    return {key: json.loads(gzip.decompress(body))["definition"] for key, body in rows}


def planned_identities(capture: Path, dialect: str) -> dict[str, dict[str, str]]:
    """Each planned model's and seed's fingerprint fields and `--changed` version hash, by node key.

    A model's `--changed` version hash is its local identity hash: the query fingerprint and the
    identity metadata keys the planner hashes, without the declared columns, comments and other
    keys that change detection compares on their own. A plan of a project never built records
    no query fingerprint, so it is computed as the planner does.
    """
    from sqlbuild._native import compute_query_hash

    document: dict[str, Any] = json.loads(capture.read_text())
    shared: dict[str, Any] = document["__shared_nodes__"]

    def resolved(value: Any) -> Any:
        while isinstance(value, dict) and set(value) == {"__shared__"}:
            value = shared[value["__shared__"]]
        return value

    found: dict[str, dict[str, str]] = {}
    audits: dict[str, list[dict[str, Any]]] = {}
    pending: list[Any] = [document]
    visited: set[int] = set()
    while pending:
        value: Any = resolved(pending.pop())
        if isinstance(value, (dict, list)):
            if id(value) in visited:
                continue
            visited.add(id(value))
        if isinstance(value, list):
            pending.extend(value)
            continue
        if not isinstance(value, dict):
            continue
        entry_type: str = str(value.get("__type__", ""))
        if entry_type.endswith(":AuditPlanEntry"):
            attached: Any = resolved(value.get("attached_target_name"))
            kind_member: str = str(resolved(value["attachment_kind"]).get("__enum__", ""))
            if attached and kind_member.endswith(".MODEL"):
                audits.setdefault(f"model:{attached}", []).append(value)
            continue
        if entry_type.endswith((":ModelPlanEntry", ":SeedPlanEntry")) and "name" in value:
            kind: str = "model" if entry_type.endswith(":ModelPlanEntry") else "seed"
            metadata_json: str = resolved(value["fingerprint_metadata_json"])
            definition: str = str(
                resolved(
                    value.get(
                        "fingerprint_query_sql" if kind == "model" else "fingerprint_definition"
                    )
                )
                or ""
            )
            definition_hash: str = str(resolved(value.get("fingerprint_definition_hash")) or "")
            if kind == "model" and not definition_hash:
                definition_hash = compute_query_hash(query_sql=definition, dialect=dialect)
            metadata: dict[str, Any] = json.loads(metadata_json)
            identity: dict[str, Any] = {
                key: metadata[key] for key in VERSION_IDENTITY_KEYS if key in metadata
            }
            local: str = hashlib.sha256(
                f"{definition_hash}\n{canonical(identity)}".encode()
            ).hexdigest()
            version_hash: str = resolved(value["fingerprint_version_hash"])
            definition_hash = definition_hash or version_hash
            found[f"{kind}:{resolved(value['name'])}"] = {
                "definition_hash": definition_hash,
                "version_hash": version_hash,
                "metadata_json": metadata_json,
                "definition": definition,
                "local_hash": local if kind == "model" else version_hash,
            }
            continue
        pending.extend(value.values())
    for key, entries in audits.items():
        if key in found:
            found[key]["metadata_json"] = with_passed_audit_gate(
                found[key]["metadata_json"], [decoded(entry, resolved) for entry in entries]
            )
    return found


def decoded(value: Any, resolved: Any) -> Any:
    """A capture value as the record, enum or plain value it was captured from."""
    from sqlbuild import _native

    def named(path: str) -> Any:
        module, name = path.split(":")
        return getattr(_native, name, None) or getattr(importlib.import_module(module), name)

    value = resolved(value)
    if isinstance(value, list):
        return tuple(decoded(item, resolved) for item in value)
    if not isinstance(value, dict):
        return value
    if "__enum__" in value:
        enum, member = str(value["__enum__"]).rsplit(".", 1)
        return getattr(named(enum), member)
    fields: dict[str, Any] = {
        key: decoded(item, resolved) for key, item in value.items() if key != "__type__"
    }
    return named(str(value["__type__"]))(**fields) if "__type__" in value else fields


def with_passed_audit_gate(metadata_json: str, audits: list[Any]) -> str:
    """`metadata_json` with the audit gate a build records once each of `audits` passed."""
    from sqlbuild._native import AUDIT_GATE_METADATA_KEY, build_audit_gate_identity
    from sqlbuild.executor.run._helpers.reuse.fingerprint_metadata import (
        render_audit_gate_metadata,
    )
    from sqlbuild.executor.run.models import AuditGateMetadata, AuditGateResultMetadata

    identity: Any = build_audit_gate_identity(audits=tuple(audits))
    results: tuple[AuditGateResultMetadata, ...] = tuple(
        AuditGateResultMetadata(
            binding_key=audit.binding_key,
            definition_fingerprint=audit.definition_fingerprint,
            execution_fingerprint=audit.execution_fingerprint,
            outcome="pass",
            fields={
                "audit_name": audit.audit_name,
                "severity": audit.severity.value,
                "run_scope_phase": audit.run_scope_phase,
                "row_count": 0,
                "attached_target_name": audit.attached_target_name,
                "attached_column_name": audit.attached_column_name,
                "always_run": audit.always_run,
                "reused": False,
            },
        )
        for audit in identity.audits
    )
    metadata: dict[str, Any] = json.loads(metadata_json)
    metadata[AUDIT_GATE_METADATA_KEY] = render_audit_gate_metadata(
        AuditGateMetadata(
            status="passed",
            binding_set_hash=identity.binding_set_hash,
            results=results,
            fields={"blocking_set_hash": identity.blocking_set_hash, "mode": "executed"},
        )
    )
    return json.dumps(metadata, sort_keys=True, separators=(",", ":"))


def inputs(node: dict[str, Any], nodes: dict[str, dict[str, Any]]) -> list[tuple[str, str]]:
    """The inputs `--changed` reads for a node: upstream nodes, sources, and through functions."""
    found: list[tuple[str, str]] = []
    seen: set[str] = set()
    pending: list[str] = list(node["deps"])
    while pending:
        dep: str = pending.pop(0)
        if dep in seen:
            continue
        seen.add(dep)
        kind, name = dep.split(":", 1)
        if kind in ("model", "seed"):
            found.append(("node", dep))
        elif kind == "source":
            found.append(("source", name))
        elif kind in FUNCTION_KINDS and dep in nodes:
            pending.extend(nodes[dep]["deps"])
        else:
            found.append(("opaque", dep))
    return sorted(found)


def upstream_first(keys: list[str], nodes: dict[str, dict[str, Any]]) -> list[str]:
    """`keys` with every node after the built nodes it reads, so each execution names theirs."""
    wanted: set[str] = set(keys)
    ordered: list[str] = []
    seen: set[str] = set()
    for start in sorted(keys):
        stack: list[tuple[str, bool]] = [(start, False)]
        while stack:
            key, done = stack.pop()
            if done:
                ordered.append(key)
                continue
            if key in seen:
                continue
            seen.add(key)
            stack.append((key, True))
            stack.extend(
                (dep, False) for dep in nodes[key]["deps"] if dep in wanted and dep not in seen
            )
    return ordered


def relation(
    warehouse: Warehouse,
    name: str,
    relation_type: str,
    columns: list[dict[str, Any]],
    location: tuple[str | None, str],
) -> dict[str, Any]:
    database, schema = location
    return {
        "state_database": database,
        "state_schema": schema,
        "name": name,
        "relation_type": relation_type,
        "columns": [
            {"name": warehouse.spelled(column["name"]), "data_type": column["type"] or "VARCHAR"}
            for column in columns
        ],
    }


def mirror_batches(
    nodes: dict[str, dict[str, Any]],
    identities: dict[str, dict[str, str]],
    *,
    built_share: float,
    changed_share: float,
    edited_keys: frozenset[str] | None,
    seed: int,
    warehouse: Warehouse,
) -> dict[str, list[dict[str, Any]]]:
    """The catalog, fingerprint, consumption and observation records of the built warehouse."""
    rng: random.Random = random.Random(seed)
    state: tuple[str | None, str] = (warehouse.database, warehouse.schema)
    models: list[str] = sorted(key for key in nodes if key.startswith("model:"))
    built: list[str] = [key for key in models if rng.random() < built_share]
    seeds: list[str] = sorted(key for key in nodes if key.startswith("seed:"))
    catalog: list[dict[str, Any]] = []
    fingerprints: list[dict[str, Any]] = []
    consumption: list[dict[str, Any]] = []
    observations: list[dict[str, Any]] = []
    for key in sorted(nodes):
        kind, name = key.split(":", 1)
        node: dict[str, Any] = nodes[key]
        if kind == "source":
            location = (node["database"] or warehouse.database, node["schema"] or warehouse.schema)
            catalog.append(
                relation(
                    warehouse,
                    warehouse.spelled(node["table"] or name),
                    "TABLE",
                    node["columns"],
                    location,
                )
            )
        elif kind == "seed":
            catalog.append(
                relation(warehouse, warehouse.spelled(name), "TABLE", node["columns"], state)
            )
    latest_execution: dict[str, str] = {}
    for position, key in enumerate([*seeds, *upstream_first(built, nodes)]):
        kind, name = key.split(":", 1)
        node = nodes[key]
        identity: dict[str, str] = identities[key]
        run_id: str = RUN_IDS[position % len(RUN_IDS)]
        built_at: datetime = SYNCED_AT - timedelta(hours=2) + timedelta(milliseconds=position * 50)
        edited: bool = kind == "model" and (
            key in edited_keys if edited_keys is not None else rng.random() < changed_share
        )
        local_hash: str = digest("edited", name) if edited else identity["local_hash"]
        fingerprints.append(
            {
                "event_id": digest("event", key)[:32],
                "state_database": warehouse.database,
                "state_schema": warehouse.schema,
                "node_type": kind,
                "node_name": name,
                "target_database": warehouse.database,
                "target_schema": warehouse.schema,
                "target_name": name,
                "run_id": run_id,
                "definition_hash": digest("edited definition", name)
                if edited
                else identity["definition_hash"],
                "version_hash": digest("edited version", name)
                if edited
                else identity["version_hash"],
                "schema_fingerprint": digest(
                    "schema", name, *[column["name"] for column in node["columns"]]
                ),
                "definition": identity["definition"].replace("SELECT", "SELECT DISTINCT", 1)
                if edited
                else identity["definition"],
                "metadata_json": identity["metadata_json"],
                "ts": iso(built_at),
            }
        )
        if kind == "model":
            materialization: str = node["materialization"]
            catalog.append(
                relation(
                    warehouse,
                    warehouse.spelled(name),
                    "VIEW" if materialization == "view" else "TABLE",
                    node["columns"],
                    state,
                )
            )
            if materialization == "incremental":
                observations.append(
                    {
                        "state_database": warehouse.database,
                        "state_schema": warehouse.schema,
                        "observation_id": digest("cursor", name)[:32],
                        "kind": "cursor_max",
                        "node": name,
                        "cursor_type": node["config"].get("cursor_type", "timestamp"),
                        "value": iso(built_at - timedelta(minutes=5)),
                        "run_id": run_id,
                        "observed_at": iso(built_at),
                    }
                )
        read: list[tuple[str, str]] = inputs(node, nodes) if kind == "model" else []
        for execution in reversed(range(EXECUTIONS)):
            recorded_at: datetime = built_at - timedelta(days=execution)
            row: dict[str, Any] = {
                "state_database": warehouse.database,
                "state_schema": warehouse.schema,
                "execution_id": digest("execution", key, str(execution))[:32],
                "run_id": run_id,
                "node_type": kind,
                "node_name": name,
                "target_database": warehouse.database,
                "target_schema": warehouse.schema,
                "target_name": name,
                "version_hash": local_hash,
                "input_count": len(read),
            }
            consumption.append(
                row
                | {
                    "phase": "started",
                    "input_kind": None,
                    "input_name": None,
                    "input_version": None,
                    "recorded_at": iso(recorded_at),
                }
            )
            succeeded_at: str = iso(recorded_at + timedelta(milliseconds=20))
            rows: list[tuple[str | None, str | None]] = [(kind, name) for kind, name in read]
            if not rows:
                rows.append((None, None))
            for input_kind, input_name in rows:
                version: str | None = None
                if input_kind is not None and input_name is not None:
                    version = (
                        latest_execution.get(input_name, "unknown")
                        if input_kind == "node"
                        else "unknown"
                    )
                consumption.append(
                    row
                    | {
                        "phase": "succeeded",
                        "input_kind": input_kind,
                        "input_name": input_name,
                        "input_version": version,
                        "recorded_at": succeeded_at,
                    }
                )
        latest_execution[key] = digest("execution", key, "0")[:32]
    for table in STATE_TABLES:
        catalog.append(
            relation(warehouse, table, "TABLE", [{"name": "run_id", "type": "VARCHAR"}], state)
        )
    for index in range(STRAY_RELATIONS):
        catalog.append(
            relation(
                warehouse,
                warehouse.spelled(f"legacy_report_{index:04d}"),
                "VIEW",
                [{"name": "id", "type": "NUMBER(38,0)"}, {"name": "value", "type": "VARCHAR"}],
                state,
            )
        )
    return {
        "catalog": catalog,
        "fingerprints": fingerprints,
        "consumption": consumption,
        "observations": observations,
    }


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("control", type=Path)
    parser.add_argument("capture", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--built-share", type=float, default=1.0)
    parser.add_argument("--changed-share", type=float, default=0.01)
    parser.add_argument("--seed", type=int, default=20261116)
    parser.add_argument("--dialect", default=DIALECT)
    parser.add_argument("--database", default=STATE_DATABASE)
    parser.add_argument("--schema", default=STATE_SCHEMA)
    parser.add_argument("--edited", action="append", metavar="NODE_KEY")
    options = parser.parse_args()
    warehouse: Warehouse = Warehouse(options.dialect, options.database or None, options.schema)
    batches = mirror_batches(
        published_nodes(options.control),
        planned_identities(options.capture, warehouse.dialect),
        built_share=options.built_share,
        changed_share=options.changed_share,
        edited_keys=None if options.edited is None else frozenset(options.edited),
        seed=options.seed,
        warehouse=warehouse,
    )
    options.out.write_text(json.dumps(batches))
    print(json.dumps({kind: len(records) for kind, records in batches.items()}))


if __name__ == "__main__":
    main()
