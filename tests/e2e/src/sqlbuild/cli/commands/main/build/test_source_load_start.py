"""A managed source loads once its own upstream ends, not once every Python node in the run ends."""

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    SourceLoadStartBuild,
    SourceLoadStartTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import run_source_load_start


@pytest.mark.parametrize(
    "test_case",
    [
        SourceLoadStartTestCase(
            description="exports reading no model",
            exports_read_a_model=False,
            concurrency=4,
            expected_first_load_before_slow_export_ended=True,
            expected_most_at_once=3,
        ),
        SourceLoadStartTestCase(
            description="exports reading a model",
            exports_read_a_model=True,
            concurrency=4,
            expected_first_load_before_slow_export_ended=True,
            expected_most_at_once=3,
        ),
        SourceLoadStartTestCase(
            description="loaders and assets share one concurrency budget",
            exports_read_a_model=False,
            concurrency=2,
            expected_first_load_before_slow_export_ended=True,
            expected_most_at_once=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_source_fed_by_a_fast_export_when_another_export_is_slow_then_it_loads_before_that_export_ends(
    tmp_path: Path, test_case: SourceLoadStartTestCase
) -> None:
    build: SourceLoadStartBuild = run_source_load_start(
        tmp_path=tmp_path,
        reads_model=test_case.exports_read_a_model,
        concurrency=test_case.concurrency,
    )

    assert build.returncode == 0, build.output
    assert build.first_load_waited_for_its_export, build.marks
    assert (
        build.first_load_before_slow_export_ended
        == test_case.expected_first_load_before_slow_export_ended
    ), build.marks
    assert build.second_load_waited_for_its_export, build.marks
    assert build.most_at_once == test_case.expected_most_at_once, build.marks


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
