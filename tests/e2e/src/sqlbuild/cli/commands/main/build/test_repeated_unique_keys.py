"""DuckDB E2E coverage: a keyed write refuses rows repeating a unique_key, or keeps the newest."""

from __future__ import annotations

import shutil
import subprocess
from dataclasses import asdict
from functools import partial
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    RepeatedKeyEdgeCaseE2ETestCase,
    RepeatedKeyFirstBuildE2ETestCase,
    RepeatedKeyNewestFirstBuildE2ETestCase,
    RepeatedKeyNewestPlacementE2ETestCase,
    RepeatedKeyRebuildE2ETestCase,
    RepeatedKeyScenarioE2ETestCase,
    RepeatedKeyScenarioRefusalE2ETestCase,
    RepeatedUniqueKeyBuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    load_repeated_keys_rows,
    prepare_repeated_keys_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPEATED_UNIQUE_KEY_CASES,
    REPO_ROOT,
    query_duckdb,
    run_repeated_key_builds,
    run_sqb,
)

_BUILD: tuple[str, ...] = ("--no-color", "build")
_EDGE_CASES: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases"
_PLACED_ROWS: str = "(1, 0, 5, 1), (1, 0, 3, 2), (2, 0, 1, 4)"
_PLACED_NEWEST: tuple[tuple[object, ...], ...] = ((1, 5, 1), (2, 1, 4))
_MERGE_KEYS: str = "incremental_strategy merge,\n  unique_key [id],"


@pytest.mark.parametrize(
    "test_case",
    [RepeatedUniqueKeyBuildE2ETestCase(**asdict(case)) for case in REPEATED_UNIQUE_KEY_CASES],
    ids=lambda case: case.description,
)
def test_given_a_keyed_model_when_a_later_batch_repeats_a_key_then_the_build_follows_its_setting(
    test_case: RepeatedUniqueKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir, db_path = prepare_repeated_keys_project(
        strategy=test_case.strategy, tmp_path=tmp_path
    )

    second: subprocess.CompletedProcess[str] = run_repeated_key_builds(
        rows=(test_case.initial_rows, test_case.loaded_rows),
        second_command=test_case.second_command,
        expected=(test_case.expected_second_exit_code, test_case.expected_fragments),
        project_dir=project_dir,
        load=partial(load_repeated_keys_rows, db_path),
    )

    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT id, updated_at, amount FROM main.merged ORDER BY id, updated_at, amount",
    )
    assert tuple(rows) == test_case.expected_rows, second.stdout + second.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyFirstBuildE2ETestCase(
            description="a delete_insert whose first build repeats a NULL key fails and leaves no table",
            strategy="incremental_strategy delete_insert,\n  unique_key [id],",
            rows="(NULL, 0, 1, 1), (1, 0, 2, 2), (NULL, 0, 2, 3)",
            expected_fragments=("R018", "id=NULL (2 rows)"),
        ),
        RepeatedKeyFirstBuildE2ETestCase(
            description="a merge whose first build holds a NULL key fails and leaves no table",
            strategy="incremental_strategy merge,\n  unique_key [id],",
            rows="(NULL, 0, 1, 1), (1, 0, 2, 2)",
            expected_fragments=("R014", "produced 1 rows with a NULL unique_key (id in 1 rows)"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_keyed_model_when_its_first_build_repeats_a_key_then_no_table_is_left(
    test_case: RepeatedKeyFirstBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir, db_path = prepare_repeated_keys_project(
        strategy=test_case.strategy, tmp_path=tmp_path
    )
    load_repeated_keys_rows(db_path, test_case.rows)

    build: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)

    output: str = build.stdout + build.stderr
    assert build.returncode == 1, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'merged'",
    ) == [(0,)], output


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyRebuildE2ETestCase(
            description="a staged replayed rebuild that repeats a key keeps the live table",
            promotion_mode="staged",
        ),
        RepeatedKeyRebuildE2ETestCase(
            description="an immediate replayed rebuild that repeats a key keeps the live table",
            promotion_mode="immediate",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_keyed_model_when_its_replayed_rebuild_repeats_a_key_then_the_live_table_stays(
    test_case: RepeatedKeyRebuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "immediate_full_rebuild"
    shutil.copytree(_EDGE_CASES / "immediate_full_rebuild", project_dir)
    project_toml: Path = project_dir / "sqlbuild_project.toml"
    _ = project_toml.write_text(
        project_toml.read_text().replace('"immediate"', f'"{test_case.promotion_mode}"')
    )
    first: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr
    seed: Path = project_dir / "sql/seeds/order_amounts.csv"
    _ = seed.write_text(seed.read_text() + "2,3,600\n")
    model: Path = project_dir / "sql/models/latest_order_amounts.sql"
    _ = model.write_text(
        model.read_text().replace("amount_cents FROM", "amount_cents + 0 AS amount_cents FROM")
    )

    rebuild: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)

    output: str = rebuild.stdout + rebuild.stderr
    assert rebuild.returncode == 1, output
    assert all(
        fragment in output
        for fragment in ("R018", "order_id=2 (2 rows)", "No rows from this build were written")
    ), output
    db_path: Path = project_dir / "shop.duckdb"
    assert (
        tuple(
            query_duckdb(
                db_path=db_path, sql="SELECT * FROM main.latest_order_amounts ORDER BY order_id"
            )
        )
        == test_case.expected_rows
    ), output
    assert (
        tuple(query_duckdb(db_path=db_path, sql="SELECT * FROM main.order_amount_totals"))
        == test_case.expected_totals
    ), output


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyNewestFirstBuildE2ETestCase(
            description="a merge's first build keeps each key's newest row and counts the rest",
            strategy="incremental_strategy merge,\n  unique_key [id],\n  newest_by updated_at,",
            rows="(1, 0, 5, 1), (1, 0, 3, 2), (1, 0, NULL, 3), (2, 0, 1, 4)",
            expected_fragments=("2 older rows skipped: newest_by updated_at",),
            expected_rows=((1, 5, 1), (2, 1, 4)),
        ),
        RepeatedKeyNewestFirstBuildE2ETestCase(
            description="a delete_insert's first build keeps a NULL key's newest row",
            strategy="incremental_strategy delete_insert,\n  unique_key [id],\n  newest_by updated_at,",
            rows="(NULL, 0, 2, 1), (NULL, 0, 4, 2), (2, 0, 1, 3)",
            expected_fragments=("1 older row skipped: newest_by updated_at",),
            expected_rows=((2, 1, 3), (None, 4, 2)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_newest_by_model_when_its_first_build_repeats_a_key_then_the_newest_row_stays(
    test_case: RepeatedKeyNewestFirstBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir, db_path = prepare_repeated_keys_project(
        strategy=test_case.strategy, tmp_path=tmp_path
    )
    load_repeated_keys_rows(db_path, test_case.rows)

    build: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)

    output: str = build.stdout + build.stderr
    assert build.returncode == 0, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert (
        tuple(
            query_duckdb(
                db_path=db_path,
                sql="SELECT id, updated_at, amount FROM main.merged ORDER BY id NULLS LAST",
            )
        )
        == test_case.expected_rows
    ), output


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyNewestPlacementE2ETestCase(
            description="a column name in the header",
            header=_MERGE_KEYS + "\n  newest_by updated_at,",
            settings="",
            expected_fragment="1 older row skipped: newest_by updated_at",
            expected_rows=_PLACED_NEWEST,
        ),
        RepeatedKeyNewestPlacementE2ETestCase(
            description="a list in the header",
            header=_MERGE_KEYS + "\n  newest_by [updated_at],",
            settings="",
            expected_fragment="1 older row skipped: newest_by updated_at",
            expected_rows=_PLACED_NEWEST,
        ),
        RepeatedKeyNewestPlacementE2ETestCase(
            description="a column name under [path_defaults]",
            header=_MERGE_KEYS,
            settings='\n[path_defaults."merged.sql"]\nnewest_by = "updated_at"\n',
            expected_fragment="1 older row skipped: newest_by updated_at",
            expected_rows=_PLACED_NEWEST,
        ),
        RepeatedKeyNewestPlacementE2ETestCase(
            description="a list under [path_defaults]",
            header=_MERGE_KEYS,
            settings='\n[path_defaults."merged.sql"]\nnewest_by = ["updated_at"]\n',
            expected_fragment="1 older row skipped: newest_by updated_at",
            expected_rows=_PLACED_NEWEST,
        ),
        RepeatedKeyNewestPlacementE2ETestCase(
            description="a column name under [defaults]",
            header=_MERGE_KEYS,
            settings='\n[defaults]\nnewest_by = "updated_at"\n',
            expected_fragment="1 older row skipped: newest_by updated_at",
            expected_rows=_PLACED_NEWEST,
        ),
        RepeatedKeyNewestPlacementE2ETestCase(
            description="a list under [defaults]",
            header=_MERGE_KEYS,
            settings='\n[defaults]\nnewest_by = ["updated_at"]\n',
            expected_fragment="1 older row skipped: newest_by updated_at",
            expected_rows=_PLACED_NEWEST,
        ),
        RepeatedKeyNewestPlacementE2ETestCase(
            description="a list of two under [defaults], the second breaking a tie on the first",
            header=_MERGE_KEYS,
            settings='\n[defaults]\nnewest_by = ["loaded_at", "updated_at"]\n',
            expected_fragment="1 older row skipped: newest_by loaded_at, updated_at",
            expected_rows=_PLACED_NEWEST,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_newest_by_in_the_header_path_defaults_or_defaults_when_a_merge_repeats_a_key_then_the_newest_row_stays(
    test_case: RepeatedKeyNewestPlacementE2ETestCase, tmp_path: Path
) -> None:
    project_dir, db_path = prepare_repeated_keys_project(
        strategy=test_case.header, tmp_path=tmp_path, settings=test_case.settings
    )
    load_repeated_keys_rows(db_path, _PLACED_ROWS)

    build: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)

    output: str = build.stdout + build.stderr
    assert build.returncode == 0, output
    assert test_case.expected_fragment in output, output
    assert (
        tuple(
            query_duckdb(
                db_path=db_path, sql="SELECT id, updated_at, amount FROM main.merged ORDER BY id"
            )
        )
        == test_case.expected_rows
    ), output


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyEdgeCaseE2ETestCase(
            description=(
                "each order keeps its newest event, a later column breaking a tie, and the append "
                "and replace_key models keep every event, on a first build and a full refresh"
            ),
            edge_case="repeated_keys",
            expected_status=((1, "shipped"), (2, "cancelled")),
            expected_sequence=((1, "shipped"), (2, "cancelled"), (3, "paid"), (None, "paid")),
            expected_unkeyed_rows=(("order_events_appended", 9), ("order_events_replaced", 9)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_the_repeated_keys_edge_case_when_building_then_each_key_keeps_its_newest_row(
    test_case: RepeatedKeyEdgeCaseE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / test_case.edge_case
    shutil.copytree(_EDGE_CASES / test_case.edge_case, project_dir)

    db_path: Path = project_dir / "shop.duckdb"
    command: tuple[str, ...]
    for command in (_BUILD, (*_BUILD, "--full-refresh")):
        build: subprocess.CompletedProcess[str] = run_sqb(command=command, project_dir=project_dir)

        output: str = build.stdout + build.stderr
        assert build.returncode == 0, output
        assert (
            tuple(
                query_duckdb(
                    db_path=db_path,
                    sql="SELECT order_id, status FROM main.latest_order_status ORDER BY order_id",
                )
            )
            == test_case.expected_status
        ), output
        assert (
            tuple(
                query_duckdb(
                    db_path=db_path,
                    sql="SELECT order_id, status FROM main.latest_order_sequence ORDER BY order_id",
                )
            )
            == test_case.expected_sequence
        ), output
        assert (
            tuple(
                query_duckdb(
                    db_path=db_path,
                    sql=(
                        "SELECT 'order_events_appended', count(*) FROM main.order_events_appended"
                        " UNION ALL SELECT 'order_events_replaced', count(*)"
                        " FROM main.order_events_replaced ORDER BY 1"
                    ),
                )
            )
            == test_case.expected_unkeyed_rows
        ), output


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyScenarioE2ETestCase(
            description="newest_by models fully built from repeated keys keep each key's newest row",
            scenario="newest_order_events",
            expected_summary="PASS=1  FAIL=0  TOTAL=1",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_the_repeated_keys_edge_case_when_running_its_scenario_then_each_key_keeps_its_newest_row(
    tmp_path: Path, test_case: RepeatedKeyScenarioE2ETestCase
) -> None:
    project_dir: Path = tmp_path / "repeated_keys"
    shutil.copytree(_EDGE_CASES / "repeated_keys", project_dir)

    scenario: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "scenario", "test", "--run-on", "warehouse", test_case.scenario),
        project_dir=project_dir,
    )

    output: str = scenario.stdout + scenario.stderr
    assert scenario.returncode == 0, output
    assert test_case.expected_summary in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        RepeatedKeyScenarioRefusalE2ETestCase(
            description="a scenario builds a keyed merge in full, so its repeated key fails",
            strategy="incremental_strategy merge,\n  unique_key [id],",
            expected_fragments=("R018", "id=1 (2 rows)"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_keyed_merge_scenario_when_its_fixture_repeats_a_key_then_the_scenario_fails(
    tmp_path: Path, test_case: RepeatedKeyScenarioRefusalE2ETestCase
) -> None:
    project_dir, _ = prepare_repeated_keys_project(strategy=test_case.strategy, tmp_path=tmp_path)
    scenario_file: Path = project_dir / "tests/scenarios/repeated_orders.sql"
    scenario_file.parent.mkdir(parents=True)
    _ = scenario_file.write_text(
        'SCENARIO (description "A scenario builds the merge in full, so a repeated key fails.");\n'
        "WITH\n"
        "__source__orders AS (\n"
        "  SELECT 1 AS id, 0 AS loaded_at, 1 AS updated_at, 10 AS amount\n"
        "  UNION ALL SELECT 1, 0, 2, 20\n"
        "),\n"
        "__expected__merged AS (\n"
        "  SELECT 1 AS id, 1 AS updated_at, 10 AS amount\n"
        "  UNION ALL SELECT 1, 2, 20\n"
        ")\n"
    )

    scenario: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "scenario", "test", "--run-on", "warehouse", "repeated_orders"),
        project_dir=project_dir,
    )

    output: str = scenario.stdout + scenario.stderr
    assert scenario.returncode == 1, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
