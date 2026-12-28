"""Dynamic stderr logging handler."""

from __future__ import annotations

from dagnet.diagnostics.classes.dynamic_stderr_handler import (
    DynamicStderrHandler as DagnetStderrHandler,
)

from sqlbuild._native import shared_transient_line_coordinator


class DynamicStderrHandler(DagnetStderrHandler):
    """Stream handler that follows the current stderr and keeps clear of live progress lines."""

    def _write(self, text: str) -> None:
        shared_transient_line_coordinator().write_persistent(stream=self.stream, text=text)
