"""Python-node execution exceptions."""

from __future__ import annotations

from sqlbuild.executor.python_nodes.constants import STEP_CANCELLED_MESSAGE


class StepCancelled(KeyboardInterrupt, BaseException):
    """A step ended after its cancel callbacks ran; `external_work` says why it may still run."""

    def __init__(self, *, node: str, external_work: str | None) -> None:
        self.node: str = node
        self.external_work: str | None = external_work
        super().__init__(STEP_CANCELLED_MESSAGE)
