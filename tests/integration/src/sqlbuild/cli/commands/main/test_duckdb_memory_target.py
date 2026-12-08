"""A DuckDB `:memory:` connection keeps one database for the whole process, and one without `database` fails."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any, cast

import pytest

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    MemoryReviewTestCase,
    MemoryTargetBuildsTestCase,
    MemoryTargetsTestCase,
    MissingDuckDbDatabaseTestCase,
    SeparateMemoryProjectsTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    MEMORY_SHOP_DEV_TARGET_TOML,
    main,
    run_build,
    run_plan_json,
    write_memory_shop_project,
)

_TARGET_ON_LOCAL: str = '[targets.{name}]\nconnection = "local"\nschema = "memory_shop"\n'
_INLINE_TARGET: str = (
    '[targets.{name}]\nschema = "memory_shop"\n\n[targets.{name}.connection]\n'
    'database = ":memory:"\nattach = [{{ path = "{side}", alias = "side" }}]\n\n'
)
_SHARED: dict[str, str] = {
    "orders": "no_change",
    "order_events": "no_change",
    "order_customers": "no_change",
    "order_regions": "no_change",
    "order_totals": "normal_incremental",
}
_FIRST_RUNS: dict[str, str] = {
    "orders": "first_run",
    "order_events": "first_run",
    "order_customers": "first_run",
    "order_regions": "first_run",
    "order_totals": "first_run",
}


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
        MemoryTargetsTestCase(
            description="a target on the same connection shares its database, as with a file",
            targets_toml=_TARGET_ON_LOCAL.format(name="dev") + _TARGET_ON_LOCAL.format(name="ci"),
            expected_reasons=_SHARED,
        ),
        MemoryTargetsTestCase(
            description="a target on another :memory: connection starts from an empty database",
            targets_toml=(
                '[connections.other]\ndatabase = ":memory:"\n\n'
                + _TARGET_ON_LOCAL.format(name="dev")
                + '[targets.ci]\nconnection = "other"\nschema = "memory_shop"\n'
            ),
            expected_reasons=_FIRST_RUNS,
        ),
        MemoryTargetsTestCase(
            description="inline connections with different attachments never share a database",
            targets_toml=_INLINE_TARGET.format(name="dev", side="dev_side.duckdb")
            + _INLINE_TARGET.format(name="ci", side="ci_side.duckdb"),
            expected_reasons=_FIRST_RUNS,
        ),
        MemoryTargetsTestCase(
            description="inline connections with the same settings share a database",
            targets_toml=_INLINE_TARGET.format(name="dev", side="side.duckdb")
            + _INLINE_TARGET.format(name="ci", side="side.duckdb"),
            expected_reasons=_SHARED,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_memory_targets_when_one_builds_then_the_other_shares_only_its_connections_database(
    test_case: MemoryTargetsTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    write_memory_shop_project(
        project_dir=tmp_path,
        connection_toml='database = ":memory:"\n',
        targets_toml=test_case.targets_toml,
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
        MemoryReviewTestCase(
            description="a same-values edit builds in the review schema and compares clean by key",
            edited_files={
                "sql/models/order_customers.sql": (
                    "MODEL (description 'Order customers.', materialized table, unique_key order_id);\n\n"
                    'SELECT order_id FROM __ref("orders") WHERE order_id IS NOT NULL\n'
                )
            },
            expected_exit_code=0,
            expected_status="passed",
            expected_node_statuses={"order_customers": "ok"},
        )
    ],
    ids=lambda case: case.description,
)
def test_given_memory_target_when_reviewing_in_the_process_that_built_it_then_review_reads_its_build(
    test_case: MemoryReviewTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    write_memory_shop_project(
        project_dir=tmp_path,
        connection_toml='database = ":memory:"\n',
        targets_toml=MEMORY_SHOP_DEV_TARGET_TOML + '\n[git]\nbase_ref = "main"\n',
    )
    for git_arguments in (
        ("init", "--quiet", "--initial-branch", "main"),
        ("add", "--all"),
        ("commit", "--quiet", "--message", "Orders."),
        ("checkout", "--quiet", "-b", "feature"),
    ):
        _ = subprocess.run(
            ["git", "-c", "user.name=Orders", "-c", "user.email=orders@example.com"]
            + ["-C", str(tmp_path), *git_arguments],
            check=True,
            capture_output=True,
        )
    build_exit_code, output = run_build(project_dir=tmp_path, flags=(), capsys=capsys)
    assert build_exit_code == 0, output
    for relative_path, text in test_case.edited_files.items():
        _ = (tmp_path / relative_path).write_text(text, encoding="utf-8")

    exit_code: int = main(
        ["--project-dir", str(tmp_path), "--no-color", "review", "--json", "--against", "dev"]
    )

    out: str
    err: str
    out, err = capsys.readouterr()
    assert exit_code == test_case.expected_exit_code, out + err
    document: dict[str, Any] = json.loads(out)
    assert document["status"] == test_case.expected_status, out
    nodes: list[dict[str, Any]] = document["nodes"]
    assert {node["name"]: node["status"] for node in nodes} == test_case.expected_node_statuses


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
