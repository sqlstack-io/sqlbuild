"""DuckDB E2E coverage: a watermark model with allow_partial_period false loads only ended days."""

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    PinnedClockBuild,
    WatermarkEndedPeriodsTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    WATERMARK_INPUT_KINDS,
    watermark_rows_after_each_build,
)

_ENDED_PERIODS: str = "\n  allow_partial_period false,"
_CAPPED_FROM_START: str = "\n  microbatch_limit (max_batches 3, action cap_from_start),"
_BUILD: tuple[str, ...] = ("--no-color", "build")
_ENDED_BEFORE_DAY_ZERO: dict[int, tuple[int, int]] = {-3: (2, 1), -2: (2, 1), -1: (2, 1)}


@pytest.mark.parametrize(
    "test_case",
    [
        WatermarkEndedPeriodsTestCase(
            description="a noon build with events through noon loads only the ended days",
            options=_ENDED_PERIODS,
            cursor_start_day=-3,
            builds=(PinnedClockBuild("noon build", 0, "12:00", 1, _BUILD),),
            expected_rows=(_ENDED_BEFORE_DAY_ZERO,),
        ),
        WatermarkEndedPeriodsTestCase(
            description="a later build the same day loads nothing new",
            options=_ENDED_PERIODS,
            cursor_start_day=-3,
            builds=(
                PinnedClockBuild("noon build", 0, "12:00", 1, _BUILD),
                PinnedClockBuild("evening build", 0, "18:00", 1, _BUILD),
            ),
            expected_rows=(_ENDED_BEFORE_DAY_ZERO, _ENDED_BEFORE_DAY_ZERO),
        ),
        WatermarkEndedPeriodsTestCase(
            description="a build three days later catches up every ended day",
            options=_ENDED_PERIODS,
            cursor_start_day=-3,
            builds=(
                PinnedClockBuild("noon build", 0, "12:00", 1, _BUILD),
                PinnedClockBuild("build three days later", 3, "12:00", 2, _BUILD),
            ),
            expected_rows=(
                _ENDED_BEFORE_DAY_ZERO,
                {-3: (2, 1), -2: (2, 2), -1: (2, 2), 0: (2, 2), 1: (2, 2), 2: (2, 2)},
            ),
        ),
        WatermarkEndedPeriodsTestCase(
            description="capped from start, builds after a gap catch up the ended days oldest first",
            options=_ENDED_PERIODS + _CAPPED_FROM_START,
            cursor_start_day=-1,
            builds=(
                PinnedClockBuild("noon build", 0, "12:00", 1, _BUILD),
                PinnedClockBuild("build four days later", 4, "12:00", 2, _BUILD),
                PinnedClockBuild("second catch-up build", 4, "13:00", 3, _BUILD),
                PinnedClockBuild("third catch-up build", 4, "14:00", 4, _BUILD),
                PinnedClockBuild("build after catching up", 4, "15:00", 5, _BUILD),
            ),
            expected_rows=(
                {-1: (2, 1)},
                {-1: (2, 2), 0: (2, 2), 1: (2, 2)},
                {-1: (2, 2), 0: (2, 3), 1: (2, 3), 2: (2, 3)},
                {-1: (2, 2), 0: (2, 3), 1: (2, 4), 2: (2, 4), 3: (2, 4)},
                {-1: (2, 2), 0: (2, 3), 1: (2, 4), 2: (2, 5), 3: (2, 5)},
            ),
        ),
        WatermarkEndedPeriodsTestCase(
            description="by default a noon build also loads the day in progress",
            options="",
            cursor_start_day=-3,
            builds=(PinnedClockBuild("noon build", 0, "12:00", 1, _BUILD),),
            expected_rows=({**_ENDED_BEFORE_DAY_ZERO, 0: (2, 1)},),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_watermark_model_at_a_pinned_clock_when_building_then_only_allowed_periods_load(
    test_case: WatermarkEndedPeriodsTestCase, tmp_path: Path
) -> None:
    rows_by_input_kind: dict[str, tuple[dict[int, tuple[int, int]], ...]] = {
        input_kind: watermark_rows_after_each_build(
            test_case=test_case, input_kind=input_kind, tmp_path=tmp_path / input_kind
        )
        for input_kind in WATERMARK_INPUT_KINDS
    }

    assert rows_by_input_kind == dict.fromkeys(WATERMARK_INPUT_KINDS, test_case.expected_rows)
