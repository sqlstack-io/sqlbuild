"""E2E coverage for Ctrl+C stopping a SQLLoad run whose statement waits on a Postgres lock."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    InterruptedLockedBuild,
    LockedLoadInterruptE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    duckdb_loaded_tables,
    interrupt_build_waiting_on_lock,
    postgres_sink_rows,
    prepare_delivered_sink_project,
    prepare_postgres_source_load_project,
)

_INTERRUPTED: int = 130
# Well under the 60 s a sink's lock is held, so only an interrupted statement stops it in time.
_PROMPT_STOP_SECONDS: float = 20.0


@pytest.mark.parametrize(
    "test_case",
    [
        LockedLoadInterruptE2ETestCase(
            description="a sink's insert waiting on a lock is interrupted and appends nothing",
            prepare=prepare_delivered_sink_project,
            release_after_seconds=60.0,
            left=postgres_sink_rows,
            expected_left=3,
            expected_fragment="cancelled after 0 rows",
        ),
        LockedLoadInterruptE2ETestCase(
            description="a load whose plan waited on a lock reports its table cancelled, not failed",
            prepare=prepare_postgres_source_load_project,
            release_after_seconds=2.0,
            left=duckdb_loaded_tables,
            expected_left=(),
            expected_fragment="not started: the load was cancelled",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sqlload_run_waiting_on_a_postgres_lock_when_ctrl_c_then_it_stops_and_keeps_nothing(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: LockedLoadInterruptE2ETestCase,
) -> None:
    project_dir: Path = test_case.prepare(
        tmp_path=tmp_path, config=postgres_e2e_config, schema=sink_schema
    )

    run: InterruptedLockedBuild = interrupt_build_waiting_on_lock(
        project_dir=project_dir,
        config=postgres_e2e_config,
        table=f"{sink_schema}.orders",
        release_after_seconds=test_case.release_after_seconds,
    )
    left: object = test_case.left(
        project_dir=project_dir, config=postgres_e2e_config, schema=sink_schema
    )

    assert (
        run.sigint_ignored,
        run.returncode,
        run.stop_seconds < _PROMPT_STOP_SECONDS,
        left,
        test_case.expected_fragment in run.output,
    ) == (False, _INTERRUPTED, True, test_case.expected_left, True), (
        f"stopped after {run.stop_seconds:.1f}s\n{run.output}"
    )
