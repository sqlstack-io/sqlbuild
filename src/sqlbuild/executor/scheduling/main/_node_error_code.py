"""The error code of an exception raised by a node's own work."""

from __future__ import annotations

from sqlbuild._native import error_code
from sqlbuild.executor.build.constants import BUILD_WORKER_FAILED_CODE


def node_error_code(error: BaseException) -> str:
    """`error`'s own code when it has one, else N001: the node's own work raised."""

    return error_code(error=error, fallback_code=BUILD_WORKER_FAILED_CODE)
