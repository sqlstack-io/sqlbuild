"""Public executor entrypoint to end a process whose cancelled step an exit would wait for."""

from __future__ import annotations

import atexit
import os
import sys

from sqlbuild.executor.python_nodes.main._abandoned_steps_running import abandoned_steps_running


def exit_past_abandoned_steps(
    *, exit_code: int, last_line: str | None = None, thread_outlived: bool = False
) -> None:
    """End at once after the exit hooks and `last_line`, if an item's thread outlived its pool.

    `thread_outlived` names another thread that may still call into Python, which interpreter
    shutdown would abort."""

    if not (thread_outlived or abandoned_steps_running()):
        return
    atexit._run_exitfuncs()
    _ = sys.stdout.flush()
    if last_line is not None:
        _ = sys.stderr.write(f"{last_line}\n")
    _ = sys.stderr.flush()
    os._exit(exit_code)
