"""A file column kept beside a partition column it differs from only in case fails `sqb plan` when
its files disagree on its type, as any other column does."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pyarrow as pa
import pyarrow.parquet as pq
import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.load._test_types import CaseTwinTypesE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    run_sqb,
)

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/loads/case_twin_types"
_PARTITIONED: str = (_FIXTURE / "partitioned_orders.yml").read_text()
_PINNED_CONFLICT: str = (
    "column ORDER_DATE is float in newer files but int in order_date=2026-01-01/a.parquet, "
    "and its pinned type int does not hold both; pin a type that holds both"
)
_CONFLICT: str = (
    "column ORDER_DATE is float in newer files but int in order_date=2026-01-01/a.parquet; "
    "pin a type that holds both"
)


@pytest.mark.parametrize(
    "test_case",
    [
        CaseTwinTypesE2ETestCase(
            description="a declared type that holds neither file's type fails plan, naming both",
            partitioned_yml=_PARTITIONED,
            expected_error=_PINNED_CONFLICT,
        ),
        CaseTwinTypesE2ETestCase(
            description="an undeclared column fails plan, naming both files' types",
            partitioned_yml=_PARTITIONED.split("    columns:\n")[0],
            expected_error=_CONFLICT,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_kept_case_twin_whose_files_disagree_on_its_type_when_planning_then_plan_fails(
    tmp_path: Path, test_case: CaseTwinTypesE2ETestCase
) -> None:
    landing: Path = tmp_path / "landing" / "orders"
    (landing / "order_date=2026-01-01").mkdir(parents=True)
    (landing / "order_date=2026-01-02").mkdir()
    pq.write_table(
        pa.table(
            {
                "id": pa.array([1], pa.int64()),
                "ORDER_DATE": pa.array([20260101], pa.int64()),
                "order_date": ["2026-01-01"],
            }
        ),
        landing / "order_date=2026-01-01" / "a.parquet",
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="case_twin_types",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "case_twin_types"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                '[connections.local]\ndatabase = "shop.duckdb"\n\n'
                f'[connections.landing]\nkind = "filesystem"\nroot = "{(tmp_path / "landing").as_posix()}"\n\n'
                '[targets.dev]\nconnection = "local"\nschema = "dev"\nloader_schema = "raw"\n'
            ),
            "sql/sources/shop.yml": (_FIXTURE / "orders.yml").read_text(),
        },
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "load"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr

    pq.write_table(
        pa.table({"id": pa.array([2], pa.int64()), "ORDER_DATE": pa.array([20260102.0])}),
        landing / "order_date=2026-01-02" / "b.parquet",
    )
    (project_dir / "sql" / "sources" / "shop.yml").write_text(test_case.partitioned_yml)
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan"), project_dir=project_dir
    )

    output: str = " ".join((plan.stdout + plan.stderr).split())
    assert (plan.returncode, test_case.expected_error in output) == (1, True), output
