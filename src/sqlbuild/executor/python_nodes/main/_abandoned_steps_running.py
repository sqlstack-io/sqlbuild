"""Public executor entrypoint to tell whether a cancelled step still runs on its thread."""

from __future__ import annotations

import threading

from sqlbuild.executor.python_nodes.constants import ABANDONABLE_THREAD_PREFIX


def abandoned_steps_running() -> bool:
    """Whether a Python step a cancel stopped waiting for still runs, outliving its pool."""

    return any(
        thread.name.startswith(ABANDONABLE_THREAD_PREFIX) for thread in threading.enumerate()
    )
