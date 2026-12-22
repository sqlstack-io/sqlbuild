"""Structured debug event entrypoint."""

import logging

from dagnet.diagnostics.main.log_debug_event import log_debug_event as _log_debug_event

from sqlbuild.diagnostics.main._host import diagnostic_host


def log_debug_event(*, logger: logging.Logger, message: str, **context: object) -> None:
    """Log a structured diagnostics event without SQL."""

    log_result: None = _log_debug_event(
        diagnostic_host=diagnostic_host(), logger=logger, message=message, **context
    )
    return log_result
