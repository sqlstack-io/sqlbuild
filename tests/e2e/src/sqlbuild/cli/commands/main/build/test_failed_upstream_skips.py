"""Real-CLI coverage that nothing runs downstream of a failure, however the build was selected.

The project is DuckShop's failed-upstream edge case.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    FailedUpstreamSkipE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    run_sqb,
    table_exists,
)

_DATABASE: str = "shop.duckdb"
_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/loaders/failed_upstream"
_ROUND_TRIPS: str = "\n[settings]\nallow_warehouse_round_trips = true\n"


def _project_files(*, round_trip: bool) -> dict[str, str]:
    """DuckShop's failed-upstream case, in its round-trip shape when `round_trip` is set."""

    files: dict[str, str] = {
        "sqlbuild_project.toml": (
            'name = "failed_upstream"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
            f'[connection]\ndatabase = "{_DATABASE}"\n\n[targets.dev]\nschema = "main"\n'
            f"{_ROUND_TRIPS if round_trip else ''}"
        )
    }
    for tree in ("project", "round_trip") if round_trip else ("project",):
        root: Path = _FIXTURE / tree
        files.update(
            (path.relative_to(root).as_posix(), path.read_text(encoding="utf-8"))
            for path in sorted(root.rglob("*"))
            if path.is_file()
        )
    return files


def _listed(source: str) -> tuple[str, ...]:
    """A selection naming each node, as a job's frozen selection does, with the source as `source`.

    The loader itself is not named, so only the source joins it to the assets it depends on.
    """

    return ("-s", "fetch_orders", "clean_orders", "stage_orders", source, "orders_from_bucket")


@pytest.mark.parametrize(
    "test_case",
    [
        FailedUpstreamSkipE2ETestCase(
            description="an asset fails before its loader in the whole build",
            round_trip=False,
            fail="FAIL_FETCH",
            selector=(),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset fails before its loader, listed by name as a job's selection is",
            round_trip=False,
            fail="FAIL_FETCH",
            selector=_listed("bucket_orders"),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset fails before its loader, listed as a source",
            round_trip=False,
            fail="FAIL_FETCH",
            selector=_listed("source:bucket_orders"),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset reading SQL fails before its round-trip loader",
            round_trip=True,
            fail="FAIL_FETCH",
            selector=(),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset reading SQL fails before its round-trip loader, listed as a source",
            round_trip=True,
            fail="FAIL_FETCH",
            selector=_listed("source:bucket_orders"),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
        ),
        FailedUpstreamSkipE2ETestCase(
            description="a loader fails before the loader that depends on it",
            round_trip=False,
            fail="FAIL_LOAD",
            selector=(),
            expected_calls=("fetch_orders", "clean_orders", "stage_orders", "bucket_orders"),
            expected_reason="upstream bucket_orders failed",
        ),
        FailedUpstreamSkipE2ETestCase(
            description="nothing fails, so every node runs once",
            round_trip=False,
            fail=None,
            selector=(),
            expected_calls=(
                "fetch_orders",
                "clean_orders",
                "stage_orders",
                "bucket_orders",
                "bucket_totals",
            ),
            expected_reason=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_failed_upstream_when_building_then_nothing_downstream_of_it_runs(
    tmp_path: Path, test_case: FailedUpstreamSkipE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="failed_upstream",
        repo_files=_project_files(round_trip=test_case.round_trip),
    )
    calls_file: Path = tmp_path / "calls.txt"
    calls_file.touch()
    env: dict[str, str] = {"CALLS_FILE": str(calls_file)}
    if test_case.fail is not None:
        env[test_case.fail] = "1"

    result = run_sqb(
        command=("build", "--json", *test_case.selector), project_dir=project_dir, env=env
    )

    calls: tuple[str, ...] = tuple(calls_file.read_text(encoding="utf-8").split())
    assert sorted(calls) == sorted(test_case.expected_calls), result.stdout + result.stderr
    built: bool = table_exists(db_path=project_dir / _DATABASE, table_name="orders_from_bucket")
    if test_case.expected_reason is None:
        assert result.returncode == 0, result.stdout + result.stderr
        assert built
        return
    assert result.returncode != 0, result.stdout + result.stderr
    nodes: dict[str, dict[str, object]] = {
        str(node["name"]): node for node in json.loads(result.stdout)["assets"]
    }
    assert nodes["orders_from_bucket"]["skip_reason"] == test_case.expected_reason, result.stdout
    assert not built
