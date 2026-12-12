"""Verify's DuckDB E2E matrix: every shard on a full run, else the shards a change focuses."""

from __future__ import annotations

import argparse
import json
from pathlib import Path

from scripts.verify_focus._helpers.shards import focused_shards, shard_paths
from scripts.verify_focus.constants import MAKEFILE, SHARDS


def run_verify_focus(argv: list[str] | None = None) -> int:
    """Print the DuckDB E2E matrix as JSON: every shard with --full, else the shards whose tests or
    guarded product code the NUL-separated changed paths touch."""
    parser: argparse.ArgumentParser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path.cwd())
    parser.add_argument("--changed-paths", type=Path, required=True)
    parser.add_argument("--full", action="store_true")
    arguments: argparse.Namespace = parser.parse_args(argv)
    changed: tuple[str, ...] = tuple(
        path for path in arguments.changed_paths.read_text().split("\0") if path
    )
    names: tuple[str, ...] = (
        tuple(name for name, _target, _variable in SHARDS)
        if arguments.full
        else focused_shards(
            changed=changed, paths=shard_paths((arguments.root / MAKEFILE).read_text())
        )
    )
    matrix: list[dict[str, str]] = [
        {"name": name, "target": target} for name, target, _variable in SHARDS if name in names
    ]
    print(json.dumps(matrix, separators=(",", ":")))
    return 0
