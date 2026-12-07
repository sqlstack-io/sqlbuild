"""Move one of SQLBuild's pins to its newest release, for the weekly pin bump workflow.

    python3 -I .github/scripts/pin_bump.py sqlbabel   # SQLBabel and sqlclean, together
    python3 -I .github/scripts/pin_bump.py sqlload    # SQLLoad's crates and Python package

`sqlbabel` takes sqlclean's newest release tag and the SQLBabel commit that release builds on,
so Cargo.lock keeps one SQLBabel revision and the Python package matches its Rust crates.
`sqlload` takes the newest `sqlload-api` on PyPI, once crates.io has the same version.

Rewrites Cargo.toml and pyproject.toml in the current directory and writes `version=` and
`changed=` lines to GITHUB_OUTPUT (or stdout). The caller refreshes uv.lock and Cargo.lock.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

SQLBABEL_REPOSITORY: str = "https://github.com/sqlstack-io/sqlbabel"
SQLCLEAN_REPOSITORY: str = "https://github.com/sqlstack-io/sqlclean"
SQLCLEAN_MANIFEST: str = (
    "https://raw.githubusercontent.com/sqlstack-io/sqlclean/{commit}/Cargo.toml"
)
SQLLOAD_PYPI: str = "https://pypi.org/pypi/sqlload-api/json"
SQLLOAD_CRATE: str = "https://crates.io/api/v1/crates/{crate}/{version}"
SQLLOAD_CRATES: tuple[str, ...] = ("sqlload", "sqlload-python-host")
USER_AGENT: str = "sqlstack-io/sqlbuild pin bump"
SQLBABEL_PIN: re.Pattern[str] = re.compile(
    r'(git = "https://github\.com/sqlstack-io/sqlbabel\.git", rev = ")([0-9a-f]{40})(")'
)
SQLCLEAN_PIN: re.Pattern[str] = re.compile(
    r'(^sqlclean = \{ git = "https://github\.com/sqlstack-io/sqlclean\.git", rev = ")'
    r'([0-9a-f]{40})(")',
    re.MULTILINE,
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


def bump_sqlbabel(cargo: str, pyproject: str) -> tuple[str, str, str]:
    sqlclean_tags = release_tags(SQLCLEAN_REPOSITORY)
    sqlclean_version = max(sqlclean_tags)
    sqlclean_commit = sqlclean_tags[sqlclean_version]
    manifest: str = fetch(SQLCLEAN_MANIFEST.format(commit=sqlclean_commit)).decode()
    revs: set[str] = {match.group(2) for match in SQLBABEL_PIN.finditer(manifest)}
    if len(revs) != 1:
        raise SystemExit(f"sqlclean v{dotted(sqlclean_version)} pins SQLBabel to {revs}.")
    rev: str = revs.pop()
    versions = [
        version for version, commit in release_tags(SQLBABEL_REPOSITORY).items() if commit == rev
    ]
    if len(versions) != 1:
        raise SystemExit(
            f"sqlclean v{dotted(sqlclean_version)} builds on {rev}, no SQLBabel release."
        )
    version: str = dotted(versions[0])
    cargo = replace(SQLBABEL_PIN, cargo, rev, "Cargo.toml")
    cargo = replace(SQLCLEAN_PIN, cargo, sqlclean_commit, "Cargo.toml")
    pin: re.Pattern[str] = re.compile(r'("sqlbabel==)([0-9.]+)(")')
    pyproject = replace(pin, pyproject, version, "pyproject.toml")
    return cargo, pyproject, f"{version} with sqlclean {dotted(sqlclean_version)}"


def bump_sqlload(cargo: str, pyproject: str) -> tuple[str, str, str]:
    version: str = json.loads(fetch(SQLLOAD_PYPI))["info"]["version"]
    for crate in SQLLOAD_CRATES:
        # Raises on a 404: the crates follow PyPI by minutes, so the next run picks the version up.
        fetch(SQLLOAD_CRATE.format(crate=crate, version=version))
        pin: re.Pattern[str] = re.compile(
            rf'(^{crate} = \{{ version = "=)([0-9.]+)(")', re.MULTILINE
        )
        cargo = replace(pin, cargo, version, "Cargo.toml")
    pin = re.compile(r'("sqlload-api==)([0-9.]+)(")')
    pyproject = replace(pin, pyproject, version, "pyproject.toml")
    return cargo, pyproject, version


def main() -> int:
    bumps = {"sqlbabel": bump_sqlbabel, "sqlload": bump_sqlload}
    if len(sys.argv) != 2 or sys.argv[1] not in bumps:
        raise SystemExit(f"usage: pin_bump.py {{{','.join(bumps)}}}")
    cargo_path, pyproject_path = Path("Cargo.toml"), Path("pyproject.toml")
    cargo: str = cargo_path.read_text(encoding="utf-8")
    pyproject: str = pyproject_path.read_text(encoding="utf-8")
    new_cargo, new_pyproject, version = bumps[sys.argv[1]](cargo, pyproject)
    changed: bool = (new_cargo, new_pyproject) != (cargo, pyproject)
    if changed:
        cargo_path.write_text(new_cargo, encoding="utf-8")
        pyproject_path.write_text(new_pyproject, encoding="utf-8")
    lines: str = f"version={version}\nchanged={str(changed).lower()}\n"
    output: str | None = os.environ.get("GITHUB_OUTPUT")
    if output:
        with open(output, "a", encoding="utf-8") as handle:
            handle.write(lines)
    print(lines, end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
