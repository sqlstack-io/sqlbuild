from __future__ import annotations

from pathlib import Path

from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT

_SEED_COLUMN_NAMES: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/seed_column_names"
SEED_COLUMN_NAME_ROWS: tuple[tuple[object, ...], ...] = (
    (1, "auth-1", "first order", "ref-1"),
    (2, "auth-2", "second order", "ref-2"),
)


def seed_column_name_files() -> dict[str, str]:
    """The DuckShop edge case whose seed columns are a reserved word, a name with a space and a mixed-case name."""

    return {
        str(path.relative_to(_SEED_COLUMN_NAMES)): path.read_text(encoding="utf-8")
        for path in sorted((_SEED_COLUMN_NAMES / "sql").rglob("*.*"))
    }
