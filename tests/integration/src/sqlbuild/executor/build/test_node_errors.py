"""An error raised while one node does its own work fails that node, whatever its kind: its
dependents are skipped, every independent node still runs, and the build is not stopped."""

from __future__ import annotations

import logging
from itertools import product
from pathlib import Path
from typing import Any

import pytest

import sqlbuild.executor.build._helpers.load_node as load_node_module
import sqlbuild.executor.build._helpers.scheduler as scheduler_helpers_module
import sqlbuild.executor.build.classes.build_scheduler as build_scheduler_module
import sqlbuild.executor.load.main._execute as load_execute_module
from tests.integration.src.sqlbuild.executor.build._test_types import (
    DroppedConnectionTestCase,
    NodeErrorTestCase,
    NodeOutcomesTestCase,
    UnrecordedLoadTestCase,
)
from tests.integration.src.sqlbuild.executor.build.helpers import (
    NODE_KINDS_NODES,
    build_node_kinds_project,
    closing_connection_in,
    dropping_connection_in,
    dropping_load_connection_in,
    raising_in,
    without_load_projects,
)

# Each kind: the module and function its node runs through, the node, the nodes its failure skips,
# how its failure message starts, and its error code. A `@loader` source with no upstream loads
# before the scheduler starts, and its own handler names the loader phase that failed.
_KINDS: tuple[tuple[Any, str, str, tuple[str, ...], str, str], ...] = (
    (
        build_scheduler_module,
        "execute_seed",
        "regions",
        ("region_count",),
        "{type}: {error}",
        "N001",
    ),
    (
        load_execute_module,
        "run_on_engine",
        "landed_events",
        ("event_count",),
        "Loader write failed: {error}",
        "N001",
    ),
    (load_node_module, "run_load", "shop", ("order_count",), "{type}: {error}", "N001"),
    (
        scheduler_helpers_module,
        "execute_function",
        "udf__doubled",
        ("doubled",),
        "{type}: {error}",
        "N001",
    ),
    (
        scheduler_helpers_module,
        "execute_sql_test",
        "test_revenue",
        ("revenue_share",),
        "{type}: {error}",
        "N001",
    ),
    (
        build_scheduler_module,
        "_dispatch_model",
        "revenue",
        ("revenue_share",),
        "{type}: {error}",
        "N001",
    ),
)
_ERRORS: tuple[Exception, ...] = (
    OSError("connection reset by peer"),
    TimeoutError("read timed out"),
    Exception("unexpected reply"),
)


@pytest.mark.parametrize(
    "test_case",
    [
        NodeErrorTestCase(
            description=f"{type(error).__name__} in {node}: it fails, the rest of the build runs",
            module=module,
            injection_point=point,
            node=node,
            error=error,
            expected_reason=reason.format(type=type(error).__name__, error=error),
            expected_skipped=skipped,
            expected_code=code,
        )
        for (module, point, node, skipped, reason, code), error in product(_KINDS, _ERRORS)
    ],
    ids=lambda case: case.description,
)
def test_given_a_node_raising_when_building_then_only_it_fails_and_its_dependents_skip(
    test_case: NodeErrorTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(
        test_case.module,
        test_case.injection_point,
        raising_in(
            test_case.node, test_case.error, getattr(test_case.module, test_case.injection_point)
        ),
    )

    run, outcomes, codes = build_node_kinds_project(tmp_path=tmp_path, capsys=capsys)

    assert run.exit_code == 1, run.output
    assert str(outcomes[test_case.node][1]).startswith(test_case.expected_reason), outcomes
    assert {name: outcome[0] for name, outcome in outcomes.items()} == {
        **dict.fromkeys(NODE_KINDS_NODES, "success"),
        **dict.fromkeys(test_case.expected_skipped, "skipped"),
        test_case.node: "failed",
    }, run.output
    assert codes == {test_case.node: (test_case.expected_code, test_case.expected_code)}, codes


@pytest.mark.parametrize(
    "test_case",
    [
        NodeOutcomesTestCase(
            description="a load raising an OSError reports its failure",
            wrap=lambda: raising_in(
                "shop", OSError("connection reset by peer"), load_node_module.run_load
            ),
            injection_point=(load_node_module, "run_load"),
            expected_outcomes={
                "shop": ("failed", "OSError: connection reset by peer"),
                "order_count": ("skipped", None),
            },
        ),
        NodeOutcomesTestCase(
            description="a bug in SQLBuild's own load code says where it was raised",
            wrap=lambda: without_load_projects(build_scheduler_module.execute_build_load_node),
            injection_point=(build_scheduler_module, "execute_build_load_node"),
            expected_outcomes={
                "shop": (
                    "failed",
                    "KeyError raised in SQLBuild's own code at "
                    "sqlbuild.executor.build._helpers.load_node:",
                ),
                "order_count": ("skipped", None),
                "revenue_share": ("success", None),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failing_load_when_building_then_its_outcome_and_reason_are_recorded(
    test_case: NodeOutcomesTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    module, name = test_case.injection_point
    monkeypatch.setattr(module, name, test_case.wrap())

    run, outcomes, codes = build_node_kinds_project(tmp_path=tmp_path, capsys=capsys)

    assert run.exit_code == 1, run.output
    assert "[N001]" not in run.output, run.output
    assert {
        node: (outcomes[node][0], str(outcomes[node][1] or "")[: len(message or "")] or None)
        for node, (_, message) in test_case.expected_outcomes.items()
    } == test_case.expected_outcomes, outcomes


@pytest.mark.parametrize(
    "test_case",
    [
        UnrecordedLoadTestCase(
            description="a load whose own connection drops reports its error, not the recording's",
            node="shop",
            expected_skipped=("order_count",),
            expected_lines=frozenset(
                {
                    "✗ shop  ConnectionResetError: connection reset by peer",
                    "Its node result row was not recorded: ConnectionException: "
                    "Connection Error: Connection already closed!",
                }
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_dropping_its_connection_when_building_then_it_fails_with_its_own_error(
    test_case: UnrecordedLoadTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(
        load_node_module,
        "run_load",
        dropping_load_connection_in(test_case.node, load_node_module.run_load),
    )

    run, outcomes, codes = build_node_kinds_project(tmp_path=tmp_path, capsys=capsys)

    assert run.exit_code == 1, run.output
    assert test_case.expected_lines <= set(map(str.strip, run.output.splitlines())), run.output
    assert {name: outcome[0] for name, outcome in outcomes.items()} == {
        **dict.fromkeys(NODE_KINDS_NODES, "success"),
        **dict.fromkeys(test_case.expected_skipped, "skipped"),
        test_case.node: "failed",
    }, run.output


@pytest.mark.parametrize(
    "test_case",
    [
        DroppedConnectionTestCase(
            description="a model dropping its connection fails; the next node gets a new one",
            drop=dropping_connection_in,
            node="revenue",
            expected_skipped=("revenue_share",),
            expected_warnings=["A warehouse connection that stopped responding was replaced"],
        ),
        DroppedConnectionTestCase(
            description="a model failing on its closed connection fails; the next node gets a new one",
            drop=closing_connection_in,
            node="revenue",
            expected_skipped=("revenue_share",),
            expected_warnings=["A warehouse connection that stopped responding was replaced"],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_node_dropping_its_connection_when_building_then_the_next_node_gets_a_new_one(
    test_case: DroppedConnectionTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    caplog: pytest.LogCaptureFixture,
) -> None:
    monkeypatch.setattr(
        build_scheduler_module,
        "_dispatch_model",
        test_case.drop(test_case.node, build_scheduler_module._dispatch_model),
    )

    run, outcomes, codes = build_node_kinds_project(tmp_path=tmp_path, capsys=capsys)
    messages: list[str] = list(map(logging.LogRecord.getMessage, caplog.records))

    assert {name: outcome[0] for name, outcome in outcomes.items()} == {
        **dict.fromkeys(NODE_KINDS_NODES, "success"),
        **dict.fromkeys(test_case.expected_skipped, "skipped"),
        test_case.node: "failed",
    }, run.output
    assert list(filter(lambda message: "stopped responding" in message, messages)) == (
        test_case.expected_warnings
    )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
