"""SQLBuild calls DagNet's functions instead of copying them, or lists a reviewed copy and why."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from scripts.dagnet_copies._helpers.copies import copy_errors
from scripts.dagnet_copies._helpers.sources import pinned_dagnet


def run_dagnet_copies_check(argv: list[str] | None = None) -> int:
    """Print each copy error and fail, or confirm SQLBuild keeps no unlisted copy."""
    parser: argparse.ArgumentParser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path.cwd())
    parser.add_argument(
        "--dagnet", type=Path, help="a DagNet checkout; default: the one SQLBuild's Cargo lock pins"
    )
    arguments: argparse.Namespace = parser.parse_args(argv)
    errors: tuple[str, ...] = copy_errors(
        root=arguments.root, dagnet=arguments.dagnet or pinned_dagnet(arguments.root)
    )
    if errors:
        print("SQLBuild copies DagNet functions:", file=sys.stderr)
        for error in errors:
            print(f"- {error}", file=sys.stderr)
        return 1
    print("SQLBuild keeps no unlisted copy of a DagNet function.")
    return 0
