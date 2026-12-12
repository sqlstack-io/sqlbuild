"""Crate code-line cap check: fensu with each cap raised by its allowances, and exact growth."""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

from scripts.line_caps._helpers.config import (
    parse_allowances,
    raised_caps,
    tracked_caps,
    with_caps,
)
from scripts.line_caps._helpers.counting import base_checkout, crate_counts, run_fensu
from scripts.line_caps._helpers.growth import growth_errors
from scripts.line_caps._helpers.revisions import changed_since, commit_files, tree_files
from scripts.line_caps.constants import BASE_ENVIRONMENT_VARIABLE, FENSU_FILE
from scripts.line_caps.models import Allowance, CapChange


def run_line_caps_check(argv: list[str] | None = None) -> int:
    """Run fensu with every crate cap raised by its allowances; with a base, also require each
    allowance this change adds to equal the code lines it adds to that crate, and fail a cap
    raised other than by folding allowances. `--fold` folds every allowance into its cap."""
    parser: argparse.ArgumentParser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path.cwd())
    parser.add_argument("--base", default=os.environ.get(BASE_ENVIRONMENT_VARIABLE, ""))
    parser.add_argument("--fold", action="store_true")
    parser.add_argument("fensu_arguments", nargs=argparse.REMAINDER)
    arguments: argparse.Namespace = parser.parse_args(argv)
    root: Path = arguments.root
    fensu_text, files = tree_files(root)
    caps: dict[str, int] = tracked_caps(fensu_text)
    allowances, errors = parse_allowances(files=files, caps=caps)
    if arguments.fold:
        return _fold(root=root, fensu_text=fensu_text, caps=caps, allowances=allowances)
    if arguments.base and not errors:
        errors = _growth(root=root, base=arguments.base, caps=caps, head=(files, allowances))
    for error in errors:
        print(f"line cap: {error}", file=sys.stderr)
    fensu_arguments: tuple[str, ...] = tuple(
        argument for argument in arguments.fensu_arguments if argument != "--"
    )
    status: int = run_fensu(
        root=root,
        caps=raised_caps(caps=caps, allowances=allowances),
        arguments=fensu_arguments,
    )
    return 1 if errors else status


def _growth(
    *,
    root: Path,
    base: str,
    caps: dict[str, int],
    head: tuple[dict[str, str], tuple[Allowance, ...]],
) -> tuple[str, ...]:
    files, allowances = head
    base_text, base_files = commit_files(root=root, commit=base)
    base_caps: dict[str, int] = tracked_caps(base_text)
    base_allowances, _ = parse_allowances(files=base_files, caps=base_caps | caps)
    edited: tuple[str, ...] = tuple(
        file for file, text in sorted(base_files.items()) if files.get(file, text) != text
    )
    if edited:
        return tuple(f"{file} is on the base already; fold it, don't edit it" for file in edited)
    head_files: set[str] = set(files)
    base_names: set[str] = {allowance.file for allowance in base_allowances}
    added: tuple[Allowance, ...] = tuple(a for a in allowances if a.file not in base_names)
    folded: tuple[Allowance, ...] = tuple(a for a in base_allowances if a.file not in head_files)
    measured: tuple[str, ...] = tuple(
        cap
        for cap in caps
        if any(a.cap == cap for a in added)
        or changed_since(root=root, commit=base, paths=(str(Path(cap).parent),))
    )
    base_counts: dict[str, int] = {}
    head_counts: dict[str, int] = {}
    if measured:
        head_counts = crate_counts(root=root, caps=measured)
        with base_checkout(root=root, base=base) as checkout:
            base_counts = crate_counts(root=checkout, caps=measured)
        for cap in measured:
            print(
                f"line cap: {cap} has {base_counts[cap]} code lines on the base, "
                f"{head_counts[cap]} here"
            )
    return growth_errors(
        CapChange(
            base_caps=base_caps,
            head_caps=caps,
            added=added,
            folded=folded,
            base_counts=base_counts,
            head_counts=head_counts,
        )
    )


def _fold(
    *, root: Path, fensu_text: str, caps: dict[str, int], allowances: tuple[Allowance, ...]
) -> int:
    (root / FENSU_FILE).write_text(
        with_caps(fensu_text=fensu_text, caps=raised_caps(caps=caps, allowances=allowances))
    )
    for file in sorted({allowance.file for allowance in allowances}):
        (root / file).unlink()
        print(f"line cap: folded {file}")
    return 0
