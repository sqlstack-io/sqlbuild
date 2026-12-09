"""The reason a run's statements can't be confirmed stopped when another principal ran them."""

from __future__ import annotations

from sqlbuild.adapter.contract.constants import UNRECORDED_PRINCIPAL


def other_principal_reason(
    *, run_id: str, statements: str, ran_as: str | None, worker: str | None, remedy: str
) -> str:
    """Name both principals and what would let this worker see and cancel the other's work."""

    return (
        f"can't confirm run {run_id}'s {statements} stopped: they ran as "
        f"{ran_as or UNRECORDED_PRINCIPAL}, this worker is {worker or UNRECORDED_PRINCIPAL}. "
        f"{remedy}"
    )
