"""Independent Python assets in a build run beside each other, up to the build's `concurrency`.

The root they share is a Python asset, so they run before the SQL build, or a SQL model, so they
run beside it once the model is built.
"""

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    FAN_OUT_EXPORTS,
    FAN_OUT_SLEEP_SECONDS,
    PythonFanOutBuild,
    PythonFanOutBuildTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import run_fan_out


@pytest.mark.parametrize(
    "test_case",
    [
        PythonFanOutBuildTestCase(
            description="a Python root at concurrency 4 runs all four exports at once",
            concurrency=4,
            exports_read_a_model=False,
            expected_most_at_once=4,
            expected_fan_out_at_most_seconds=2 * FAN_OUT_SLEEP_SECONDS,
        ),
        PythonFanOutBuildTestCase(
            description="a Python root at concurrency 2 runs at most two exports at once",
            concurrency=2,
            exports_read_a_model=False,
            expected_most_at_once=2,
            expected_fan_out_at_most_seconds=3 * FAN_OUT_SLEEP_SECONDS,
        ),
        PythonFanOutBuildTestCase(
            description="a Python root at concurrency 1 runs the exports one after another",
            concurrency=1,
            exports_read_a_model=False,
            expected_most_at_once=1,
            expected_fan_out_at_most_seconds=2 * len(FAN_OUT_EXPORTS) * FAN_OUT_SLEEP_SECONDS,
        ),
        PythonFanOutBuildTestCase(
            description="a model root at concurrency 4 runs all four exports at once",
            concurrency=4,
            exports_read_a_model=True,
            expected_most_at_once=4,
            expected_fan_out_at_most_seconds=2 * FAN_OUT_SLEEP_SECONDS,
        ),
        PythonFanOutBuildTestCase(
            description="a model root at concurrency 2 runs at most two exports at once",
            concurrency=2,
            exports_read_a_model=True,
            expected_most_at_once=2,
            expected_fan_out_at_most_seconds=3 * FAN_OUT_SLEEP_SECONDS,
        ),
        PythonFanOutBuildTestCase(
            description="a model root at concurrency 1 runs the exports one after another",
            concurrency=1,
            exports_read_a_model=True,
            expected_most_at_once=1,
            expected_fan_out_at_most_seconds=2 * len(FAN_OUT_EXPORTS) * FAN_OUT_SLEEP_SECONDS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_independent_python_assets_when_building_then_they_run_beside_each_other_up_to_concurrency(
    tmp_path: Path, test_case: PythonFanOutBuildTestCase
) -> None:
    build: PythonFanOutBuild = run_fan_out(
        tmp_path=tmp_path,
        concurrency=test_case.concurrency,
        reads_model=test_case.exports_read_a_model,
    )

    assert build.returncode == 0, build.output
    assert build.most_at_once == test_case.expected_most_at_once, build
    assert build.fan_out_seconds <= test_case.expected_fan_out_at_most_seconds, build
    assert min(build.upstream_gaps.values()) >= 0, build
    assert build.logged_exporters == [(name, name) for name in FAN_OUT_EXPORTS], build.output
    assert build.recalled_exporters == [
        (f"asset:{name}", f"asset:{name}") for name in FAN_OUT_EXPORTS
    ]


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
