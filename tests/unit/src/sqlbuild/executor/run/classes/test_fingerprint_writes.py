from __future__ import annotations

import threading
from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor

import pytest

from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.types import FingerprintRowsWriter, FingerprintTableLocation
from tests.unit.src.sqlbuild.executor.run.classes._test_types import (
    FingerprintSetupTestCase,
    HeldFlushTestCase,
)
from tests.unit.src.sqlbuild.executor.run.classes.helpers import (
    failing_writer,
    model_fingerprint,
    recording_writer,
)

_LOCATION: FingerprintTableLocation = ("analytics", "orders")


@pytest.mark.parametrize(
    "test_case",
    [
        FingerprintSetupTestCase(
            description="a writer arriving during setup waits and then skips the setup",
            first_writer_finishes=True,
            expected_requests=(True, False),
        ),
        FingerprintSetupTestCase(
            description="a writer arriving during a failed setup sets the table up itself",
            first_writer_finishes=False,
            expected_requests=(True, True),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_concurrent_writers_when_setting_up_a_table_then_only_one_sets_it_up_at_a_time(
    test_case: FingerprintSetupTestCase,
) -> None:
    writes: FingerprintWrites = FingerprintWrites()
    first_entered: threading.Event = threading.Event()
    second_started: threading.Event = threading.Event()
    requests: list[bool] = []
    finish_actions: dict[bool, Callable[[bool], None]] = {
        True: lambda _requested: writes.written(location=_LOCATION),
        False: lambda _requested: None,
    }

    def first_writer() -> None:
        with writes.setting_up(location=_LOCATION) as requested:
            requests.append(requested)
            first_entered.set()
            _ = second_started.wait(timeout=5)
            finish_actions[test_case.first_writer_finishes](requested)

    def second_writer() -> None:
        _ = first_entered.wait(timeout=5)
        second_started.set()
        with writes.setting_up(location=_LOCATION) as requested:
            requests.append(requested)

    with ThreadPoolExecutor(max_workers=2) as pool:
        futures: list[Future[None]] = [pool.submit(first_writer), pool.submit(second_writer)]
        _ = [future.result(timeout=10) for future in futures]

    assert tuple(requests) == test_case.expected_requests


@pytest.mark.parametrize(
    "test_case",
    [
        HeldFlushTestCase(
            description="unchanged rows are written once per schema, in schema order",
            held=(("sales", "orders"), ("finance", "invoices"), ("sales", "returns")),
            make_writer=recording_writer,
            expected_written=(("finance", ("invoices",)), ("sales", ("orders", "returns"))),
            expected_unrecorded=None,
        ),
        HeldFlushTestCase(
            description="failed schemas count all their rows and report the first error",
            held=(("sales", "orders"), ("finance", "invoices"), ("sales", "returns")),
            make_writer=failing_writer,
            expected_written=(),
            expected_unrecorded=(3, "finance is read-only (1 rows)"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_held_rows_when_flushing_then_each_schema_writes_once_and_failures_are_counted(
    test_case: HeldFlushTestCase,
) -> None:
    writes: FingerprintWrites = FingerprintWrites()
    held: tuple[bool, ...] = tuple(
        writes.holds(
            location=("analytics", schema),
            previous=model_fingerprint(schema=schema, name=name, run_id="run_1"),
            current=model_fingerprint(schema=schema, name=name, run_id="run_2"),
        )
        for schema, name in test_case.held
    )
    written: list[tuple[str, tuple[str, ...]]] = []
    write: FingerprintRowsWriter = test_case.make_writer(written)

    unrecorded: tuple[int, str] | None = writes.flush(write=write)

    assert all(held)
    assert tuple(written) == test_case.expected_written
    assert unrecorded == test_case.expected_unrecorded
    assert writes.flush(write=write) is None
