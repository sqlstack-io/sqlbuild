"""SQLBabel's pins: the Python package's version and the commits the Rust crates build from."""

from __future__ import annotations

import subprocess
import tomllib
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

from scripts.sqlbabel_pin.constants import (
    CARGO_FILE,
    CARGO_LOCK_FILE,
    EXACT_PIN,
    GIT_SOURCE_PREFIX,
    PACKAGE_NAME,
    PEELED_SUFFIX,
    PYPROJECT_FILE,
    QUERY_MARK,
    RESOLVED_COMMIT_MARK,
    RETIRED_GIT,
    SQLBABEL_GIT,
    TAG_PREFIX,
    TAGS_REF_PREFIX,
)


def python_version(pyproject: Mapping[str, Any]) -> str | None:
    """The exact version `pyproject.toml` pins the sqlbabel package to, if it pins one."""
    requirement: str
    for requirement in pyproject.get("project", {}).get("dependencies", ()):
        name, separator, version = requirement.partition(EXACT_PIN)
        if separator and name.strip() == PACKAGE_NAME:
            return version.strip()
    return None


def crate_revs(cargo: Mapping[str, Any]) -> dict[str, str | None]:
    """Each workspace dependency on SQLBabel's repository and the git rev it pins, if any."""
    dependencies: Mapping[str, Any] = cargo.get("workspace", {}).get("dependencies", {})
    return {
        name: spec.get("rev")
        for name, spec in dependencies.items()
        if isinstance(spec, Mapping) and spec.get("git") == SQLBABEL_GIT
    }


def locked_commits(lock: Mapping[str, Any]) -> dict[str, tuple[str, str]]:
    """Each locked package built from a SQLBabel or SQLQuack checkout: its repository and commit."""
    locked: dict[str, tuple[str, str]] = {}
    package: Mapping[str, Any]
    for package in lock.get("package", ()):
        source: str = package.get("source", "")
        location, _, commit = source.removeprefix(GIT_SOURCE_PREFIX).partition(RESOLVED_COMMIT_MARK)
        repository: str = location.partition(QUERY_MARK)[0]
        if source.startswith(GIT_SOURCE_PREFIX) and repository in (SQLBABEL_GIT, RETIRED_GIT):
            locked[f"{package['name']} {package['version']}"] = (repository, commit)
    return locked


def tag_commit(version: str) -> str | None:
    """The commit SQLBabel's release tag for `version` points at, or None without that tag."""
    tag: str = f"{TAGS_REF_PREFIX}{TAG_PREFIX}{version}"
    listed: str = subprocess.run(
        ["git", "ls-remote", SQLBABEL_GIT, tag, f"{tag}{PEELED_SUFFIX}"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    refs: dict[str, str] = {}
    for line in listed.splitlines():
        sha, _, ref = line.partition("\t")
        refs[ref] = sha
    return refs.get(f"{tag}{PEELED_SUFFIX}", refs.get(tag))


def pin_errors(
    *,
    version: str | None,
    revs: Mapping[str, str | None],
    locked: Mapping[str, tuple[str, str]],
    commit_of: Callable[[str], str | None],
) -> tuple[str, ...]:
    """Why the crates and the package are not pinned to the same SQLBabel release."""
    if version is None:
        return (f"{PYPROJECT_FILE} does not pin {PACKAGE_NAME} with {EXACT_PIN}",)
    if not revs:
        return (f"{CARGO_FILE} has no dependency on {SQLBABEL_GIT}",)
    commit: str | None = commit_of(version)
    if commit is None:
        return (f"{SQLBABEL_GIT} has no tag {TAG_PREFIX}{version}",)
    pinned: tuple[str, ...] = tuple(
        f"{CARGO_FILE} pins {name} to rev {rev}, not {commit}, the commit of "
        f"{TAG_PREFIX}{version} that {PYPROJECT_FILE} pins"
        for name, rev in sorted(revs.items())
        if rev != commit
    )
    return pinned + tuple(
        f"{CARGO_LOCK_FILE} builds {package} from {repository} at {resolved}, not {SQLBABEL_GIT} "
        f"at {commit}; move the dependency that needs it to {TAG_PREFIX}{version}"
        for package, (repository, resolved) in sorted(locked.items())
        if (repository, resolved) != (SQLBABEL_GIT, commit)
    )


def get_sqlbabel_pin_errors(root: Path) -> tuple[str, ...]:
    """Why the repository at `root` pins SQLBabel's crates and package to different releases."""
    with (root / PYPROJECT_FILE).open("rb") as pyproject_file:
        pyproject: dict[str, Any] = tomllib.load(pyproject_file)
    with (root / CARGO_FILE).open("rb") as cargo_file:
        cargo: dict[str, Any] = tomllib.load(cargo_file)
    with (root / CARGO_LOCK_FILE).open("rb") as lock_file:
        lock: dict[str, Any] = tomllib.load(lock_file)
    return pin_errors(
        version=python_version(pyproject),
        revs=crate_revs(cargo),
        locked=locked_commits(lock),
        commit_of=tag_commit,
    )
