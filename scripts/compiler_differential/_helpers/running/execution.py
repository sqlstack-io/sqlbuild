"""Copy a project and run every corpus command in fresh processes."""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

from scripts.compiler_differential.constants import (
    CAPTURES_DIRECTORY,
    COMMAND_TIMEOUT_SECONDS,
    COMPILED_DIRECTORY,
    EXCLUDED_ENVIRONMENT_KEYS,
    EXCLUDED_ENVIRONMENT_PREFIX,
    FAILED_COMPILE_FILES,
    FAILED_COMPILED_DIRECTORY,
    GENERATOR_ENVIRONMENT,
    MANIFEST_FILE,
    PROJECT_DIRECTORY,
    SQB_ENTRY,
    STAGE_CAPTURE_ENV_VAR,
)
from scripts.compiler_differential.models import (
    CommandOutcome,
    CorpusProject,
    DifferentialCommand,
    DifferentialOptions,
    ProjectRun,
)

_COPY_IGNORED: tuple[str, ...] = (
    "target",
    "logs",
    "__pycache__",
    ".sqlbuild",
    "*.duckdb",
    "*.duckdb.wal",
)


def run_project(
    *, project: CorpusProject, source_dir: Path, case_dir: Path, options: DifferentialOptions
) -> ProjectRun:
    """Run the project's commands in a fresh copy, keeping captures on disk."""

    workspace: Path = case_dir / PROJECT_DIRECTORY
    shutil.rmtree(workspace, ignore_errors=True)
    _ = shutil.copytree(source_dir, workspace, ignore=shutil.ignore_patterns(*_COPY_IGNORED))
    project_dir: Path = (
        workspace
        if project.project_subdirectory is None
        else workspace / project.project_subdirectory
    )
    capture_root: Path = case_dir / CAPTURES_DIRECTORY
    shutil.rmtree(capture_root, ignore_errors=True)
    outcomes: list[CommandOutcome] = []
    for index, command in enumerate(project.commands):
        capture_dir: Path | None = (
            capture_root / f"{index}-{command.label}" if options.stage_captures else None
        )
        outcomes.append(
            _run_command(
                command=command,
                project_dir=project_dir,
                environment={
                    **_command_environment(capture_dir=capture_dir),
                    **dict(command.environment),
                },
                python=options.python,
            )
        )
    return ProjectRun(
        outcomes=tuple(outcomes),
        compiled=_compiled_tree(project_dir / COMPILED_DIRECTORY),
        manifest=_optional_text(project_dir / MANIFEST_FILE),
        captures=_captures(capture_root),
        compiled_failed={
            path: text
            for path, text in _compiled_tree(project_dir / FAILED_COMPILED_DIRECTORY).items()
            if path not in FAILED_COMPILE_FILES
        },
        failed_manifest=_optional_text(project_dir / FAILED_COMPILED_DIRECTORY / "manifest.json"),
    )


def harness_environment() -> dict[str, str]:
    """Return this environment without capture or dbt settings, plus generator vars."""

    return {
        **{
            key: value
            for key, value in os.environ.items()
            if key not in EXCLUDED_ENVIRONMENT_KEYS
            and not key.startswith(EXCLUDED_ENVIRONMENT_PREFIX)
        },
        **GENERATOR_ENVIRONMENT,
    }


def _command_environment(*, capture_dir: Path | None) -> dict[str, str]:
    environment: dict[str, str] = harness_environment()
    if capture_dir is not None:
        environment[STAGE_CAPTURE_ENV_VAR] = str(capture_dir)
    return environment


def _run_command(
    *, command: DifferentialCommand, project_dir: Path, environment: dict[str, str], python: Path
) -> CommandOutcome:
    try:
        completed: subprocess.CompletedProcess[str] = subprocess.run(
            [str(python), "-c", SQB_ENTRY, "--no-color", *command.arguments],
            cwd=project_dir,
            env=environment,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="surrogateescape",
            timeout=COMMAND_TIMEOUT_SECONDS,
            check=False,
        )
    except subprocess.TimeoutExpired as error:
        return CommandOutcome(
            label=command.label,
            exit_code=-1,
            stdout=_timeout_text(error.stdout),
            stderr=_timeout_text(error.stderr),
            timed_out=True,
        )
    return CommandOutcome(
        label=command.label,
        exit_code=completed.returncode,
        stdout=completed.stdout,
        stderr=completed.stderr,
    )


def _timeout_text(value: bytes | str | None) -> str:
    if value is None:
        return ""
    return value if isinstance(value, str) else value.decode("utf-8", "surrogateescape")


def _compiled_tree(root: Path) -> dict[str, bytes]:
    if not root.is_dir():
        return {}
    return {
        path.relative_to(root).as_posix(): path.read_bytes()
        for path in sorted(root.rglob("*"))
        if path.is_file()
    }


def _optional_text(path: Path) -> str | None:
    return path.read_text(encoding="utf-8", errors="surrogateescape") if path.is_file() else None


def _captures(root: Path) -> dict[str, dict[str, Path]]:
    captures: dict[str, dict[str, Path]] = {}
    for command_dir in sorted(root.iterdir()) if root.is_dir() else ():
        captures[command_dir.name] = {
            capture.name: capture for capture in sorted(command_dir.iterdir()) if capture.is_file()
        }
    return captures
