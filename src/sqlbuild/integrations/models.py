"""Orchestrator integration runtime models."""

from __future__ import annotations

import subprocess
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import ClassVar


@dataclass(frozen=True)
class SqlBuildDagProject:
    """SQLBuild project paths and artifact preparation settings."""

    prepare_error: ClassVar[type[Exception]] = RuntimeError

    project_dir: Path
    target_path: Path = Path("target")
    dag_filename: str = "sqlbuild_dag.json"
    sqb_command: Sequence[str] = ("sqb",)
    prepare_project_cli_args: Sequence[str] = ("compile", "--dag")

    @property
    def dag_path(self) -> Path:
        """Return the SQLBuild DAG artifact path for this project."""

        return self.project_dir / self.target_path / self.dag_filename

    def prepare(self) -> None:
        """Generate the SQLBuild DAG artifact by invoking SQLBuild."""

        command: tuple[str, ...] = (
            *tuple(self.sqb_command),
            *tuple(self.prepare_project_cli_args),
            str(self.dag_path),
        )
        self.dag_path.parent.mkdir(parents=True, exist_ok=True)
        try:
            completed: subprocess.CompletedProcess[str]
            completed = subprocess.run(
                command,
                cwd=self.project_dir,
                capture_output=True,
                check=False,
                text=True,
            )
        except OSError as error:
            raise self.prepare_error(
                f"could not run SQLBuild DAG preparation command: {' '.join(command)}"
            ) from error
        if completed.returncode != 0:
            raise self.prepare_error(
                "SQLBuild DAG preparation failed with exit code "
                f"{completed.returncode}: {' '.join(command)}\n{completed.stderr}"
            )
        if not self.dag_path.exists():
            raise self.prepare_error(
                f"did not find SQLBuild DAG artifact at expected path {self.dag_path}"
            )
