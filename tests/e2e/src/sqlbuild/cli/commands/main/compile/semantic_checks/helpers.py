from __future__ import annotations

import json
import subprocess
from itertools import chain
from pathlib import Path
from typing import Any, NamedTuple, cast

from sqlbuild._native import COMPILE_REUSE_DISABLE_ENV_VAR as REUSE_DISABLE_ENV_VAR
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import run_installed_sqb


class SemanticRun(NamedTuple):
    """One compile report and exit code."""

    report: dict[str, object]
    returncode: int


def semantic_run(*, project_dir: Path, files: dict[str, str]) -> SemanticRun:
    """Write the project and compile it once."""

    for relative_path, contents in files.items():
        path: Path = project_dir / "project" / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        _ = path.write_text(contents, encoding="utf-8")
    compiled: subprocess.CompletedProcess[str] = run_installed_sqb(
        project_dir=project_dir / "project",
        args=("compile", "--json", "--no-cache"),
        env={REUSE_DISABLE_ENV_VAR: "1"},
    )
    report: dict[str, object] = json.loads(compiled.stdout.replace(str(project_dir), "<project>"))
    _ = report.pop("compile_timings", None)
    return SemanticRun(report=report, returncode=compiled.returncode)


def diagnostic_codes(report: dict[str, object]) -> tuple[str, ...]:
    """Each reported diagnostic's code, in order."""

    diagnostics: list[dict[str, Any]] = cast(list[dict[str, Any]], report["diagnostics"])
    return tuple(str(item["code"]) for item in diagnostics)


def diagnostic_helps(report: dict[str, object]) -> tuple[tuple[str, str], ...]:
    """Each reported diagnostic's code and help, in order."""

    diagnostics: list[dict[str, Any]] = cast(list[dict[str, Any]], report["diagnostics"])
    return tuple((str(item["code"]), str(item.get("help"))) for item in diagnostics)


def diagnostic_notes(report: dict[str, object]) -> frozenset[str]:
    """Every note line across the reported diagnostics."""

    diagnostics: list[dict[str, Any]] = cast(list[dict[str, Any]], report["diagnostics"])
    return frozenset(chain.from_iterable(item.get("notes", ()) for item in diagnostics))


_OPEN_SOURCES: str = (
    "sources:\n  - name: raw_carriers\n    description: Carriers.\n    schema: main\n"
    "    table: raw_carriers\n  - name: raw_shipments\n    description: Shipments.\n"
    "    schema: main\n    table: raw_shipments\n"
)
_OPEN_GROUP_SQL: str = (
    'FROM __source("raw_carriers") AS c\n'
    'JOIN __source("raw_shipments") AS s ON s.carrier_id = c.carrier_id\n'
    "GROUP BY carrier_code\n"
)


def open_group_files(*, config: str, select_list: str) -> dict[str, str]:
    """A project grouping two sources that declare no columns by an unqualified key."""

    return {
        "sqlbuild_project.toml": config,
        "sql/sources/raw.yml": _OPEN_SOURCES,
        "sql/models/carrier_shipments.sql": (
            f'MODEL (description "Shipments per carrier code");\n\nSELECT {select_list}\n'
            + _OPEN_GROUP_SQL
        ),
    }


def wide_integer_orders(*, sequence_type: str) -> str:
    """A typed orders source whose sequence column has `sequence_type`."""

    return (
        "sources:\n  - name: raw_orders\n    description: Orders feed.\n    contract: enforced\n"
        "    columns:\n      - name: order_id\n        type: BIGINT\n"
        f"      - name: order_seq\n        type: {sequence_type}\n"
    )
