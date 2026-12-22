"""SQLBuild's native diagnostic policy and progress-aware console."""

from functools import cache

from dagnet.diagnostics.models import DiagnosticHost

from sqlbuild._native import (
    SQL_PRIVATE_RECORD_FIELD,
    SQL_TEXT_FIELD,
    compute_diagnostic_log_fields,
    debug_event_record_fields,
    route_diagnostic_log_record,
    sql_log_record,
)
from sqlbuild.diagnostics.classes.diagnostics_console_formatter import DiagnosticsConsoleFormatter
from sqlbuild.diagnostics.classes.dynamic_stderr_handler import DynamicStderrHandler


def _console(*, use_color: bool) -> DynamicStderrHandler:
    handler: DynamicStderrHandler = DynamicStderrHandler()
    handler.setFormatter(DiagnosticsConsoleFormatter(use_color=use_color))
    return handler


@cache
def diagnostic_host() -> DiagnosticHost:
    """Route SQLBuild and engine records through the same SQL privacy rules."""

    return DiagnosticHost(
        loggers=("sqlbuild", "dagnet.execution"),
        sql_field=SQL_TEXT_FIELD,
        private_field=SQL_PRIVATE_RECORD_FIELD,
        sql_record=sql_log_record,
        debug_fields=debug_event_record_fields,
        diagnostic_fields=compute_diagnostic_log_fields,
        route_record=route_diagnostic_log_record,
        console=_console,
    )
