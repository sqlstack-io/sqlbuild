"""What a failed result projected from another failed result says about why it failed."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import FailureRecord


def carried_failure(result: Any) -> dict[str, FailureRecord | str | None]:
    """`failed_result` arguments for a projection of `result`: its record, else its message."""

    record: FailureRecord | None = result.failure
    if record is not None:
        return {"failure": record}
    return {"reason": result.error_message}
