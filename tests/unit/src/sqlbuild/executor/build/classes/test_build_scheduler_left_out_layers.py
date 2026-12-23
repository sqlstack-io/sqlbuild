"""Waits through nodes a build leaves out: ended nodes, and linear work at 10K models."""

from __future__ import annotations

import pytest

from tests.unit.src.sqlbuild.executor.build.classes._test_types import (
    EndedBeforeBuildTestCase,
    LeftOutLayerScaleTestCase,
)
from tests.unit.src.sqlbuild.executor.build.classes.helpers import (
    drain_counting_reads,
    drain_selected_build,
    graph_size,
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
            expected_max_reads_per_node_and_edge=8,
        ),
        LeftOutLayerScaleTestCase(
            description="2,500 readers behind a left-out hub of 4,999 selected roots",
            graph=left_out_hub_chain,
            expected_ready_at_start=4999,
            expected_dispatched=7499,
            expected_max_reads_per_node_and_edge=8,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_10k_models_with_left_out_layers_when_scheduling_then_readers_wait_in_linear_work(
    test_case: LeftOutLayerScaleTestCase,
) -> None:
    graph: tuple[dict[str, tuple[str, ...]], frozenset[str]] = test_case.graph()

    ready_at_start, dispatched, reads = drain_counting_reads(graph)

    assert (ready_at_start, dispatched) == (
        test_case.expected_ready_at_start,
        test_case.expected_dispatched,
    )
    assert reads <= test_case.expected_max_reads_per_node_and_edge * graph_size(graph)


@pytest.mark.parametrize(
    "test_case",
    [
        EndedBeforeBuildTestCase(
            description="a left-out view the build recorded as ended still passes on the new orders",
            ended=frozenset({"order_view"}),
            expected_ready_at_start=1,
            expected_order=("orders", "order_totals"),
        ),
        EndedBeforeBuildTestCase(
            description="orders that ended before the build hold nothing back",
            ended=frozenset({"orders"}),
            expected_ready_at_start=1,
            expected_order=("order_totals",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_nodes_ended_before_the_build_when_scheduling_then_readers_wait_only_for_pending_ancestors(
    test_case: EndedBeforeBuildTestCase,
) -> None:
    graph: tuple[dict[str, tuple[str, ...]], frozenset[str]] = (
        {"orders": (), "order_view": ("orders",), "order_totals": ("order_view",)},
        frozenset({"orders", "order_totals"}),
    )

    ready_at_start, dispatched = drain_selected_build(graph, test_case.ended)

    assert (ready_at_start, dispatched) == (
        test_case.expected_ready_at_start,
        test_case.expected_order,
    )
