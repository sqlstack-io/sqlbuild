"""Interrupting a logging main thread, as SIGTERM does, never strands a statement on another thread."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path
from textwrap import dedent

import pytest

from tests.integration.src.sqlbuild.runtime.compute_logs._test_types import (
    InterruptedLoggingTestCase,
)

_DEADLOCK_TIMEOUT_SECONDS: int = 120

# SIGTERM stops a build by interrupting its main thread with SIGINT, a KeyboardInterrupt at
# whatever line it runs. The program interrupts a main thread that logs progress, or looks up a
# logger, without pause, one interrupt at a time and only once the thread is inside its `try`,
# then runs a DuckDB statement on another thread, which logs its SQL. An interrupt that left a
# handler lock or logging's module lock held hangs it. The window is a few bytecodes per call,
# so it takes many interrupts to hit.
_INTERRUPTED_WHILE_LOGGING: str = dedent(
    """
    import logging
    import signal
    import sys
    import threading
    import time
    from datetime import UTC, datetime
    from pathlib import Path

    from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
    from sqlbuild.compute_logs import (
        COMPUTE_LOG_FORMAT_VERSION,
        CaptureMetadata,
        LocalFilesystemComputeLogStorage,
    )
    from sqlbuild.diagnostics.main.configure import configure_diagnostics
    from sqlbuild.diagnostics.models import DiagnosticRoutingOptions
    from sqlbuild.runtime.compute_logs.main.run_with_compute_log_capture import (
        run_with_compute_log_capture,
    )

    INTERRUPTS = 1000
    routes, main_work, project_dir = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    # Python's own Ctrl+C handling, as sqb has it, even when the test runner ignores SIGINT.
    signal.signal(signal.SIGINT, signal.default_int_handler)
    # Hand the GIL over at once, so the interrupter is not left waiting on the logging thread.
    sys.setswitchinterval(0.00001)
    main_thread = threading.get_ident()
    armed = [0]


    def interrupt_as_sigterm_does():
        for interrupt in range(1, INTERRUPTS + 1):
            while armed[0] < interrupt:
                time.sleep(0.0002)
            time.sleep(0.001)
            signal.pthread_kill(main_thread, signal.SIGINT)


    def build():
        progress = logging.getLogger("sqlbuild.executor")
        adapter = DuckDbAdapter()
        connection = adapter.connect({"database": ":memory:"})
        adapter.execute(connection=connection, sql="SELECT 1")
        progress.info("orders step started")
        if main_work == "logger lookups":
            work = lambda: logging.getLogger("orders_sync")
        else:
            work = lambda: progress.info("orders step still running")
        threading.Thread(target=interrupt_as_sigterm_does, daemon=True).start()
        handled = 0
        while handled < INTERRUPTS:
            try:
                armed[0] = handled + 1
                while True:
                    work()
            except KeyboardInterrupt:
                handled += 1
        rows = []
        statement = threading.Thread(
            target=lambda: rows.extend(
                adapter.execute(connection=connection, sql="SELECT 42").fetchall()
            )
        )
        statement.start()
        statement.join()
        print(handled, rows, file=sys.__stdout__)
        return 0


    if routes == "debug console":
        with configure_diagnostics(debug=True):
            build()
    else:
        started_at = datetime.now(UTC)
        metadata = CaptureMetadata(
            format_version=COMPUTE_LOG_FORMAT_VERSION,
            invocation_id="orders0000000000000000000000000a",
            command="build",
            project_dir=str(project_dir),
            started_at=started_at,
            capture_date=started_at.date().isoformat(),
        )
        storage = LocalFilesystemComputeLogStorage(project_dir=project_dir)
        storage.start_capture(metadata)
        run_with_compute_log_capture(
            storage=storage,
            metadata=metadata,
            failure_callback=lambda error, channel: print(channel, error, file=sys.__stderr__),
            routing_options=DiagnosticRoutingOptions(),
            operation=build,
        )
    """
)


@pytest.mark.parametrize(
    "test_case",
    (
        InterruptedLoggingTestCase(
            description="logging to the --debug console",
            routes="debug console",
            main_work="records",
            expected_stdout="1000 [(42,)]\n",
        ),
        InterruptedLoggingTestCase(
            description="logging to compute log capture",
            routes="capture",
            main_work="records",
            expected_stdout="1000 [(42,)]\n",
        ),
        InterruptedLoggingTestCase(
            description="looking up a logger",
            routes="capture",
            main_work="logger lookups",
            expected_stdout="1000 [(42,)]\n",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_main_thread_interrupted_while_logging_when_a_statement_runs_then_it_completes(
    test_case: InterruptedLoggingTestCase, tmp_path: Path
) -> None:
    # Console lines are discarded: writing them anywhere slower would hide the window.
    try:
        completed: subprocess.CompletedProcess[str] = subprocess.run(
            [
                sys.executable,
                "-c",
                _INTERRUPTED_WHILE_LOGGING,
                test_case.routes,
                test_case.main_work,
                str(tmp_path),
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=_DEADLOCK_TIMEOUT_SECONDS,
            check=False,
        )
    except subprocess.TimeoutExpired:
        pytest.fail(f"a statement after the interrupts hung for {_DEADLOCK_TIMEOUT_SECONDS}s")

    assert (completed.returncode, completed.stdout) == (0, test_case.expected_stdout)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
