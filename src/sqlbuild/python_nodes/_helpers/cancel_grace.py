"""A step's `cancel_grace`: how long its cancel callbacks may run before the step is given up."""

from __future__ import annotations

from sqlbuild._native import PythonNodeDiscoveryError, execution_limit_seconds


def cancel_grace_seconds(cancel_grace: str | None) -> int | None:
    """The whole seconds of `cancel_grace`, such as `"60s"` or `"5m"`; anything else is refused."""

    if cancel_grace is None:
        return None
    try:
        seconds: int | None = (
            execution_limit_seconds(cancel_grace) if isinstance(cancel_grace, str) else None
        )
    except ValueError:
        seconds = None
    if seconds is None:
        raise PythonNodeDiscoveryError(
            f"cancel_grace must be a positive fixed duration such as '60s' or '5m', "
            f"not {cancel_grace!r}"
        )
    return seconds
