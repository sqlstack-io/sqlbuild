"""Scale guard: waits through nodes a build leaves out stay linear in the graph's edges."""

from __future__ import annotations

from time import perf_counter

import pytest

from tests.unit.src.sqlbuild.executor.build.classes._test_types import LeftOutLayerScaleTestCase
from tests.unit.src.sqlbuild.executor.build.classes.helpers import (
    drain_selected_build,
    left_out_hub_chain,
    wide_left_out_layer,
)


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        LeftOutLayerScaleTestCase(
            description="selected staging and marts around 4,000 left-out intermediates",
            graph=wide_left_out_layer,
            expected_ready_at_start=3000,
            expected_dispatched=6000,
            expected_max_seconds=1.5,
        ),
        LeftOutLayerScaleTestCase(
            description="2,500 readers behind a left-out hub of 4,999 selected roots",
            graph=left_out_hub_chain,
            expected_ready_at_start=4999,
            expected_dispatched=7499,
            expected_max_seconds=1.5,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_10k_models_with_left_out_layers_when_scheduling_then_readers_wait_in_linear_time(
    test_case: LeftOutLayerScaleTestCase,
) -> None:
    graph: tuple[dict[str, tuple[str, ...]], frozenset[str]] = test_case.graph()
    started: float = perf_counter()

    ready_at_start, dispatched = drain_selected_build(graph)

    elapsed: float = perf_counter() - started
    assert (ready_at_start, dispatched) == (
        test_case.expected_ready_at_start,
        test_case.expected_dispatched,
    )
    assert elapsed < test_case.expected_max_seconds
