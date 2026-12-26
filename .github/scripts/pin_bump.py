"""Move one of SQLBuild's pins to its newest release, for the pin bump workflow.

    python3 -I .github/scripts/pin_bump.py sqlbabel   # SQLBabel, sqlclean and SQLMetric
    python3 -I .github/scripts/pin_bump.py sqlload    # SQLLoad's crates and Python package

`sqlbabel` takes the newest `sqlbabel` on PyPI and its release tag's commit, then moves sqlclean
and SQLMetric, which SQLBuild builds from source, to the newest commit on their main that builds
on that commit, so Cargo.lock keeps one SQLBabel revision. A sibling with no such commit yet keeps
its pin and is listed in `waiting=`.
`sqlload` takes the newest `sqlload-api` on PyPI, once crates.io has the same version.

Rewrites Cargo.toml and pyproject.toml in the current directory and writes `version=`,
`changed=` and `waiting=` lines to GITHUB_OUTPUT (or stdout). The caller refreshes uv.lock and
Cargo.lock.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

SQLBABEL_REPOSITORY: str = "https://github.com/sqlstack-io/sqlbabel"
SQLBABEL_PYPI: str = "https://pypi.org/pypi/sqlbabel/json"
# The repositories SQLBuild builds from source that build on SQLBabel themselves.
SIBLINGS: tuple[str, ...] = ("sqlclean", "sqlmetric")
SIBLING_REPOSITORY: str = "https://github.com/sqlstack-io/{name}.git"
SQLLOAD_PYPI: str = "https://pypi.org/pypi/sqlload-api/json"
SQLLOAD_CRATE: str = "https://crates.io/api/v1/crates/{crate}/{version}"
SQLLOAD_CRATES: tuple[str, ...] = ("sqlload", "sqlload-python-host")
USER_AGENT: str = "sqlstack-io/sqlbuild pin bump"
SQLBABEL_PIN: re.Pattern[str] = re.compile(
    r'(git = "https://github\.com/sqlstack-io/sqlbabel\.git", rev = ")([0-9a-f]{40})(")'
)
VERSION_TAG: re.Pattern[str] = re.compile(r"^refs/tags/v(\d+)\.(\d+)\.(\d+)(\^\{\})?$")


def fetch(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=30) as response:
        return response.read()


def release_tags(repository: str) -> dict[tuple[int, int, int], str]:
    """Each `vX.Y.Z` tag's version and the commit it points at, peeled when annotated."""
    listing: str = subprocess.run(
        ["git", "ls-remote", "--tags", repository, "v*"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    commits: dict[tuple[int, int, int], str] = {}
    for line in listing.splitlines():
        commit, ref = line.split("\t")
        match = VERSION_TAG.match(ref)
        if match is None:
            continue
        version = (int(match.group(1)), int(match.group(2)), int(match.group(3)))
        if match.group(4) or version not in commits:
            commits[version] = commit
    return commits


def dotted(version: tuple[int, int, int]) -> str:
    return ".".join(map(str, version))


def replace(pattern: re.Pattern[str], text: str, value: str, where: str) -> str:
    """`text` with every match of `pattern` pinned to `value`; at least one must match."""
    updated, count = pattern.subn(lambda match: f"{match.group(1)}{value}{match.group(3)}", text)
    if count == 0:
        raise SystemExit(f"{where} has no pin matching {pattern.pattern}.")
    return updated


def version_key(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


def pinned_version(pattern: re.Pattern[str], text: str, where: str) -> str:
    match = pattern.search(text)
    if match is None:
        raise SystemExit(f"{where} has no pin matching {pattern.pattern}.")
    return match.group(2)


def sibling_pin(name: str) -> re.Pattern[str]:
    return re.compile(
        rf'(^{name} = \{{ git = "https://github\.com/sqlstack-io/{name}\.git", rev = ")'
        r'([0-9a-f]{40})(")',
        re.MULTILINE,
    )


def git(directory: str, *arguments: str) -> str:
    return subprocess.run(
        ["git", "-C", directory, *arguments], check=True, capture_output=True, text=True
    ).stdout.strip()


def sibling_commit_on(name: str, rev: str, current: str) -> str | None:
    """The commit `name` should be pinned to so it builds on SQLBabel `rev` alone, if any.

    `current` when it already pins `rev`, so later runs on the same SQLBabel leave a moved sibling
    alone. Otherwise the newest commit on main: main's head when main's newest Cargo.toml change
    pins `rev`, else the commit before the newer change that moved away from it.
    """
    with tempfile.TemporaryDirectory() as directory:
        git(directory, "init", "-q")
        repository: str = SIBLING_REPOSITORY.format(name=name)
        git(directory, "fetch", "-q", "--filter=blob:none", repository, "main")
        if _pins_only(directory, current, rev):
            return current
        changes: list[str] = git(
            directory, "log", "--first-parent", "--format=%H", "FETCH_HEAD", "--", "Cargo.toml"
        ).split()
        newer: str | None = None
        for commit in changes:
            if _pins_only(directory, commit, rev):
                return git(directory, "rev-parse", "FETCH_HEAD" if newer is None else f"{newer}^")
            newer = commit
    return None


def _pins_only(directory: str, commit: str, rev: str) -> bool:
    """Whether `commit`'s Cargo.toml pins SQLBabel to `rev` and nothing else.

    False for a commit main's history does not hold, such as one from a deleted branch.
    """
    try:
        manifest: str = git(directory, "show", f"{commit}:Cargo.toml")
    except subprocess.CalledProcessError:
        return False
    return {match.group(2) for match in SQLBABEL_PIN.finditer(manifest)} == {rev}


def bump_sqlbabel(cargo: str, pyproject: str) -> tuple[str, str, str, tuple[str, ...]]:
    if len(SQLBABEL_PIN.findall(cargo)) != cargo.count("sqlstack-io/sqlbabel"):
        raise SystemExit("Cargo.toml pins a SQLBabel crate in a form this script cannot move.")
    version: str = json.loads(fetch(SQLBABEL_PYPI))["info"]["version"]
    pin: re.Pattern[str] = re.compile(r'("sqlbabel==)([0-9.]+)(")')
    # An equal version still runs: a sibling that was waiting may have moved to it since.
    if version_key(version) < version_key(pinned_version(pin, pyproject, "pyproject.toml")):
        print(f"pyproject.toml pins a newer sqlbabel; {version} would move it backwards.")
        return cargo, pyproject, version, ()
    tags: dict[str, str] = {
        dotted(tagged): commit for tagged, commit in release_tags(SQLBABEL_REPOSITORY).items()
    }
    rev: str | None = tags.get(version)
    if rev is None:
        # PyPI and the tag come from one release run, so the next run sees both.
        raise SystemExit(f"SQLBabel {version} is on PyPI but has no v{version} tag yet.")
    waiting: list[str] = []
    for name in SIBLINGS:
        current: str = pinned_version(sibling_pin(name), cargo, "Cargo.toml")
        commit: str | None = sibling_commit_on(name, rev, current)
        if commit is None:
            waiting.append(name)
        else:
            cargo = replace(sibling_pin(name), cargo, commit, "Cargo.toml")
    cargo = replace(SQLBABEL_PIN, cargo, rev, "Cargo.toml")
    pyproject = replace(pin, pyproject, version, "pyproject.toml")
    return cargo, pyproject, version, tuple(waiting)


def bump_sqlload(cargo: str, pyproject: str) -> tuple[str, str, str, tuple[str, ...]]:
    version: str = json.loads(fetch(SQLLOAD_PYPI))["info"]["version"]
    pin: re.Pattern[str] = re.compile(r'("sqlload-api==)([0-9.]+)(")')
    if version_key(version) < version_key(pinned_version(pin, pyproject, "pyproject.toml")):
        # PyPI falls back to an older version when the pinned one is yanked.
        print(f"pyproject.toml pins a newer sqlload-api; {version} would move it backwards.")
        return cargo, pyproject, version, ()
    for crate in SQLLOAD_CRATES:
        # Raises on a 404: the crates follow PyPI by minutes, so the next run picks the version up.
        fetch(SQLLOAD_CRATE.format(crate=crate, version=version))
        crate_pin: re.Pattern[str] = re.compile(
            rf'(^{crate} = \{{ version = "=)([0-9.]+)(")', re.MULTILINE
        )
        cargo = replace(crate_pin, cargo, version, "Cargo.toml")
    pyproject = replace(pin, pyproject, version, "pyproject.toml")
    return cargo, pyproject, version, ()


def main() -> int:
    bumps = {"sqlbabel": bump_sqlbabel, "sqlload": bump_sqlload}
    if len(sys.argv) != 2 or sys.argv[1] not in bumps:
        raise SystemExit(f"usage: pin_bump.py {{{','.join(bumps)}}}")
    cargo_path, pyproject_path = Path("Cargo.toml"), Path("pyproject.toml")
    cargo: str = cargo_path.read_text(encoding="utf-8")
    pyproject: str = pyproject_path.read_text(encoding="utf-8")
    new_cargo, new_pyproject, version, waiting = bumps[sys.argv[1]](cargo, pyproject)
    changed: bool = (new_cargo, new_pyproject) != (cargo, pyproject)
    if changed:
        cargo_path.write_text(new_cargo, encoding="utf-8")
        pyproject_path.write_text(new_pyproject, encoding="utf-8")
    lines: str = f"version={version}\nchanged={str(changed).lower()}\nwaiting={' '.join(waiting)}\n"
    output: str | None = os.environ.get("GITHUB_OUTPUT")
    if output:
        with open(output, "a", encoding="utf-8") as handle:
            handle.write(lines)
    print(lines, end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
