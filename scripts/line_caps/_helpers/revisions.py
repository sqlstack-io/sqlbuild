"""Read fensu.toml and the allowance files of the working tree or of a commit."""

from __future__ import annotations

import subprocess
from pathlib import Path

from scripts.line_caps.constants import ALLOWANCE_DIRECTORY, ALLOWANCE_SUFFIX, FENSU_FILE


def tree_files(root: Path) -> tuple[str, dict[str, str]]:
    """fensu.toml and every allowance file in the working tree, by repository path."""
    directory: Path = root / ALLOWANCE_DIRECTORY
    files: dict[str, str] = {
        f"{ALLOWANCE_DIRECTORY}/{path.name}": path.read_text()
        for path in sorted(directory.glob(f"*{ALLOWANCE_SUFFIX}"))
    }
    return (root / FENSU_FILE).read_text(), files


def commit_files(*, root: Path, commit: str) -> tuple[str, dict[str, str]]:
    """fensu.toml and every allowance file at `commit`, by repository path."""
    listed: str = _git(
        root=root, arguments=("ls-tree", "--name-only", commit, f"{ALLOWANCE_DIRECTORY}/")
    )
    files: dict[str, str] = {
        path: _git(root=root, arguments=("show", f"{commit}:{path}"))
        for path in listed.splitlines()
        if path.endswith(ALLOWANCE_SUFFIX)
    }
    return _git(root=root, arguments=("show", f"{commit}:{FENSU_FILE}")), files


def changed_since(*, root: Path, commit: str, paths: tuple[str, ...]) -> bool:
    """Whether the working tree changes any of `paths` since `commit`."""
    return bool(_git(root=root, arguments=("diff", "--name-only", commit, "--", *paths)).strip())


def merge_base(*, root: Path, commit: str) -> str:
    """The commit where HEAD left `commit`, or `commit` itself when Git cannot tell (shallow)."""
    found: subprocess.CompletedProcess[str] = subprocess.run(
        ("git", "merge-base", commit, "HEAD"), cwd=root, capture_output=True, text=True, check=False
    )
    return found.stdout.strip() or commit


def _git(*, root: Path, arguments: tuple[str, ...]) -> str:
    return subprocess.run(
        ("git", *arguments), cwd=root, capture_output=True, text=True, check=True
    ).stdout
