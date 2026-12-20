"""Running `sqb metrics` on a copy of the semantic-layer fixture."""

from __future__ import annotations

import subprocess
from pathlib import Path

from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

PROJECT_FILE: str = "sqlbuild_project.toml"
METRICS_FILE: str = "semantic/metrics.toml"
COMPILE_QUERY: tuple[str, ...] = (
    "compile",
    "--metrics",
    "total_revenue",
    "--group-by",
    "fct_orders__status",
)


def run_metrics(project_dir: Path, command: tuple[str, ...]) -> subprocess.CompletedProcess[str]:
    """`sqb metrics <command>` on `project_dir`."""

    return run_sqb(command=("--no-color", "metrics", *command), project_dir=project_dir)
