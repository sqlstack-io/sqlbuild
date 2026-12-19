"""Dynamic stderr logging handler."""

from __future__ import annotations

import logging
import sys

from sqlbuild._native import shared_transient_line_coordinator


class DynamicStderrHandler(logging.StreamHandler):
    """Stream handler that follows the current stderr and keeps clear of live progress lines."""

    def handle(self, record: logging.LogRecord) -> bool:
        """Emit without the handler lock, which an interrupt can strand; the coordinator locks."""

        filtered: logging.LogRecord | bool = self.filter(record)
        if not filtered:
            return False
        self.emit(filtered if isinstance(filtered, logging.LogRecord) else record)
        return True

    def emit(self, record: logging.LogRecord) -> None:
        self.stream = sys.stderr
        try:
            text: str = self.format(record) + self.terminator
            shared_transient_line_coordinator().write_persistent(stream=self.stream, text=text)
        except RecursionError:
            raise
        except Exception:
            self.handleError(record)

    def handleError(self, record: logging.LogRecord) -> None:
        """Isolate console failures from the command and avoid recursive fallback logging."""

        _ = record
