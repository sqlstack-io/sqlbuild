"""Discovered items take the build's slots: a set's `max_parallel` never lets a run pass `concurrency`.

The asset reads no model, so its items run before the SQL build, or reads a model, so they run
beside it once the model is built.
"""

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ITEM_FAN_OUT_ITEMS,
    PythonItemFanOutBuild,
    PythonItemFanOutTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import run_item_fan_out


@pytest.mark.parametrize(
    "test_case",
    [
        PythonItemFanOutTestCase(
            description="items that read no model run at most concurrency at once",
            concurrency=4,
            items_read_a_model=False,
            expected_most_at_once=4,
        ),
        PythonItemFanOutTestCase(
            description="items that read a model run at most concurrency at once",
            concurrency=4,
            items_read_a_model=True,
            expected_most_at_once=4,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_more_parallel_items_than_concurrency_when_building_then_the_run_stays_within_concurrency(
    tmp_path: Path, test_case: PythonItemFanOutTestCase
) -> None:
    build: PythonItemFanOutBuild = run_item_fan_out(
        tmp_path=tmp_path,
        concurrency=test_case.concurrency,
        reads_model=test_case.items_read_a_model,
    )

    assert build.returncode == 0, build.output
    assert build.items_run == ITEM_FAN_OUT_ITEMS, build
    assert build.most_at_once == test_case.expected_most_at_once, build


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
