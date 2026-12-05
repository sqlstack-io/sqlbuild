"""Compile refuses a job group in which two members build the same node, naming why each selects it."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import GroupOverlapTestCase

_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/orchestration/overlapping_members")
_GROUP_PATH: str = "orchestration/job_groups/nightly_job_group.toml"
_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "overlaps"\nadapter = "duckdb"\n\n[connection]\ndatabase = "overlaps.duckdb"\n\n'
        '[path_defaults.marts]\ntags = ["finance"]\n'
    ),
    "sql/seeds/regions.csv": "id\n1\n",
    "sql/seeds/regions.yml": (
        "seeds:\n  - name: regions\n    description: Regions.\n    columns:\n"
        "      - name: id\n        type: INTEGER\n"
    ),
    "sql/models/stg_orders.sql": (
        "MODEL (description 'Staged orders.', materialized table, tags [orders]);\n"
        'SELECT id FROM __seed("regions")\n'
    ),
    "sql/models/customers.sql": (
        "MODEL (description 'Customers.', materialized table);\n"
        'SELECT id FROM __seed("regions")\n'
    ),
    "sql/models/marts/revenue.sql": (
        "MODEL (description 'Revenue.', materialized table, tags [orders]);\n"
        'SELECT id FROM __ref("stg_orders")\n'
    ),
    **{
        f"orchestration/{path.relative_to(_FIXTURE).as_posix()}": path.read_text()
        for path in sorted(_FIXTURE.rglob("*.toml"))
    },
}


@pytest.mark.parametrize(
    "test_case",
    [
        GroupOverlapTestCase(
            description="every shared node is listed with each member's selector terms",
            group=_PROJECT_FILES[_GROUP_PATH],
            expected_lines=(
                "node model:revenue is built by 2 members of job group nightly_job_group: "
                "finance_job selects it by tag:finance (inherited from "
                '[path_defaults."marts"]); orders_job selects it by tag:orders',
                "node model:stg_orders is built by 2 members of job group nightly_job_group: "
                "customers_job selects it by stg_orders; orders_job selects it by tag:orders "
                "and +stg_orders",
                "node seed:regions is built by 2 members of job group nightly_job_group: "
                "customers_job selects it by +customers; orders_job selects it by +stg_orders",
                "hint: each node is built by exactly one member of a job group",
            ),
        ),
        GroupOverlapTestCase(
            description="a group whose members build disjoint nodes compiles",
            group=(
                'name = "nightly_job_group"\ndescription = "Customers and finance."\n'
                'jobs = ["customers_job", "finance_job"]\n'
            ),
            expected_lines=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_group_whose_members_build_the_same_node_when_compiling_then_it_fails_with_d017(
    test_case: GroupOverlapTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    files: dict[str, str] = {
        **_PROJECT_FILES,
        _GROUP_PATH: test_case.group or _PROJECT_FILES[_GROUP_PATH],
    }
    for relative_path, contents in files.items():
        destination: Path = tmp_path / relative_path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(contents, encoding="utf-8")

    exit_code: int = main(["--project-dir", str(tmp_path), "--no-color", "compile"])
    captured: str = "".join(capsys.readouterr())

    assert (exit_code != 0, "D017" in captured) == (
        bool(test_case.expected_lines),
        bool(test_case.expected_lines),
    ), f"{test_case.description}: {captured}"
    assert all(line in captured for line in test_case.expected_lines), (
        f"{test_case.description}: {captured}"
    )
