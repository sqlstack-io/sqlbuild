"""Model execution errors."""

from __future__ import annotations

from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run.constants import RUN_FINGERPRINT_FAILED_CODE


class EmptyCursorInputsError(ExecutorInputError):
    """Raised when cursor inputs have no rows, so there is no cursor window to process."""

    def __init__(
        self, *, input_names: tuple[str, ...], waiting_on_empty_inputs: bool = False
    ) -> None:
        super().__init__(f"cursor inputs have no rows: {', '.join(input_names)}")
        self.input_names: tuple[str, ...] = input_names
        self.waiting_on_empty_inputs: bool = waiting_on_empty_inputs


class FingerprintWriteError(RuntimeError):
    """Raised when a built node's fingerprint row can't be written within its retry budget."""

    code: str = RUN_FINGERPRINT_FAILED_CODE

    def __init__(self, *, kind: str, name: str, error: Exception) -> None:
        super().__init__(
            f"fingerprint write failed for {kind} '{name}': {type(error).__name__}: {error}"
        )
        self.help: str = (
            f"The {kind} was built, but its fingerprint wasn't recorded, so the next build "
            "rebuilds it."
        )
