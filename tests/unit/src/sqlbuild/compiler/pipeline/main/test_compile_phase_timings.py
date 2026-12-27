"""Deterministic compile and planning phase timing tests."""

from __future__ import annotations

import time
from pathlib import Path
from typing import cast

import pytest

import sqlbuild._native as _native
from sqlbuild._native import (
    BuildPhaseTimingTracker,
    CompilePipelineOptions,
    CompilePipelineResult,
    PartialBuildPhaseTimings,
    PhaseProgress,
    discover_project_inputs,
)
from sqlbuild.runtime.contracts.models import ConnectionHooks
from tests.unit.src.sqlbuild.compiler.pipeline.main._test_types import PipelinePhaseTimingTestCase
from tests.unit.src.sqlbuild.compiler.pipeline.main.helpers import (
    ManualClock,
    SlowConnectionDuckDbAdapter,
)


@pytest.mark.parametrize(
    "test_case",
    [
        PipelinePhaseTimingTestCase(
            description="slow planning connection is excluded from direct compilation",
            compile_seconds=2.0,
            connection_seconds=10.0,
            rules_seconds=0.0,
            expected_compile_seconds=2.0,
            expected_planning_seconds=10.0,
            expected_total_seconds=12.0,
        ),
        PipelinePhaseTimingTestCase(
            description="rules wall time is reported and excluded from compile and planning",
            compile_seconds=2.0,
            connection_seconds=10.0,
            rules_seconds=1.0,
            expected_compile_seconds=2.0,
            expected_planning_seconds=10.0,
            expected_total_seconds=13.0,
            report_progress=True,
            expected_phases=(
                ("Project compile", None),
                ("Project compile", 2.0),
                ("Model contracts", None),
                ("Model contracts", 0.0),
                ("Rules", None),
                ("Rules", 1.0),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_slow_planning_connection_when_compiling_then_direct_phases_are_disjoint(
    test_case: PipelinePhaseTimingTestCase,
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    clock: ManualClock = ManualClock()
    monkeypatch.setattr(time, "monotonic", clock)
    (tmp_path / "sqlbuild_project.toml").write_text(
        'name = "timing"\nadapter = "duckdb"\n', encoding="utf-8"
    )
    tracker: BuildPhaseTimingTracker = BuildPhaseTimingTracker(monotonic=clock)
    progress: list[PhaseProgress | str] = []
    progress_hooks: dict[bool, ConnectionHooks] = {
        True: ConnectionHooks(on_progress=progress.append),
        False: ConnectionHooks(),
    }

    with tracker.scope():
        result: CompilePipelineResult = _native.run_compile_pipeline(
            discovered_inputs=discover_project_inputs(project_dir=tmp_path),
            adapter=SlowConnectionDuckDbAdapter(
                clock=clock,
                connection_seconds=test_case.connection_seconds,
                compile_seconds=test_case.compile_seconds,
                rules_seconds=test_case.rules_seconds,
            ),
            options=CompilePipelineOptions(connection_config={}),
            hooks=progress_hooks[test_case.report_progress],
        )
    timings: PartialBuildPhaseTimings = tracker.snapshot()

    assert result.compile_seconds == test_case.expected_compile_seconds
    assert result.planning_seconds == test_case.expected_planning_seconds
    assert timings.total_seconds == test_case.expected_total_seconds
    assert (result.compile_seconds or 0) + (result.planning_seconds or 0) <= (
        timings.total_seconds or 0
    )
    head: list[PhaseProgress | str] = progress[: len(test_case.expected_phases)]
    assert all(isinstance(phase, PhaseProgress) for phase in head), progress
    assert (
        tuple((phase.name, phase.seconds) for phase in cast(list[PhaseProgress], head))
        == test_case.expected_phases
    )
