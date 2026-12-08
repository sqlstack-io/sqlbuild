"""A DuckDB target on `:memory:` keeps its own database for the whole process, and one without `database` fails."""

from __future__ import annotations

from pathlib import Path
from typing import Any, cast

import pytest

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    MemoryTargetBuildsTestCase,
    MissingDuckDbDatabaseTestCase,
    SeparateMemoryProjectsTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    run_build,
    run_plan_json,
    write_memory_shop_project,
)


@pytest.mark.parametrize(
    "test_case",
    [
        MemoryTargetBuildsTestCase(
            description="concurrent workers, then a second build in the same process",
            builds=(("--concurrency", "4"), ()),
            expected_reasons={
                "orders": "no_change",
                "order_events": "no_change",
                "order_customers": "no_change",
                "order_regions": "no_change",
                "order_totals": "normal_incremental",
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_memory_target_when_building_twice_in_one_process_then_every_connection_shares_it(
    test_case: MemoryTargetBuildsTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    write_memory_shop_project(project_dir=tmp_path, connection_toml='database = ":memory:"\n')

    for flags in test_case.builds:
        exit_code, output = run_build(project_dir=tmp_path, flags=flags, capsys=capsys)
        assert exit_code == 0, output
        assert "warning" not in output.lower(), output
        plan: dict[str, object] = run_plan_json(project_dir=tmp_path, flags=(), capsys=capsys)
        models: list[dict[str, Any]] = cast(list[dict[str, Any]], plan["models"])
        assert {model["name"]: model["reason"] for model in models} == test_case.expected_reasons


@pytest.mark.parametrize(
    "test_case",
    [
        SeparateMemoryProjectsTestCase(
            description="a second project in the process starts from an empty database",
            expected_reasons={
                "orders": "first_run",
                "order_events": "first_run",
                "order_customers": "first_run",
                "order_regions": "first_run",
                "order_totals": "first_run",
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_two_memory_projects_in_one_process_when_one_builds_then_the_other_sees_none_of_it(
    test_case: SeparateMemoryProjectsTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    built: Path = tmp_path / "built"
    untouched: Path = tmp_path / "untouched"
    for project_dir in (built, untouched):
        write_memory_shop_project(
            project_dir=project_dir, connection_toml='database = ":memory:"\n'
        )

    exit_code, output = run_build(project_dir=built, flags=(), capsys=capsys)
    assert exit_code == 0, output
    plan: dict[str, object] = run_plan_json(project_dir=untouched, flags=(), capsys=capsys)

    models: list[dict[str, Any]] = cast(list[dict[str, Any]], plan["models"])
    assert {model["name"]: model["reason"] for model in models} == test_case.expected_reasons


@pytest.mark.parametrize(
    "test_case",
    [
        SeparateMemoryProjectsTestCase(
            description="a second target of the project starts from an empty database",
            expected_reasons={
                "orders": "first_run",
                "order_events": "first_run",
                "order_customers": "first_run",
                "order_regions": "first_run",
                "order_totals": "first_run",
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_two_memory_targets_of_one_project_when_one_builds_then_the_other_sees_none_of_it(
    test_case: SeparateMemoryProjectsTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    write_memory_shop_project(
        project_dir=tmp_path, connection_toml='database = ":memory:"\n', targets=("dev", "ci")
    )

    exit_code, output = run_build(project_dir=tmp_path, flags=(), capsys=capsys)
    assert exit_code == 0, output
    plan: dict[str, object] = run_plan_json(
        project_dir=tmp_path, flags=("--target", "ci"), capsys=capsys
    )

    models: list[dict[str, Any]] = cast(list[dict[str, Any]], plan["models"])
    assert {model["name"]: model["reason"] for model in models} == test_case.expected_reasons


@pytest.mark.parametrize(
    "test_case",
    [
        MissingDuckDbDatabaseTestCase(
            description="connection with no database",
            connection_toml="",
            expected_fragments=(
                "A701",
                "the DuckDB connection has no `database`",
                "Set `database` to a file path, or `:memory:` for a throwaway database.",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_duckdb_connection_without_database_when_building_then_it_fails_naming_the_key(
    test_case: MissingDuckDbDatabaseTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    write_memory_shop_project(project_dir=tmp_path, connection_toml=test_case.connection_toml)

    exit_code, output = run_build(project_dir=tmp_path, flags=(), capsys=capsys)

    assert exit_code != 0
    for fragment in test_case.expected_fragments:
        assert fragment in output
