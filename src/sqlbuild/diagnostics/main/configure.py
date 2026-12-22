"""Diagnostics logging configuration entrypoint."""

from __future__ import annotations

from dagnet.diagnostics.classes.invocation_diagnostic_routing import InvocationDiagnosticRouting
from dagnet.diagnostics.models import DiagnosticRoutingOptions

from sqlbuild.diagnostics.main._host import diagnostic_host


def configure_diagnostics(
    *,
    debug: bool,
    use_color: bool = False,
    invocation_id: str = "programmatic",
    project_roots: tuple[str, ...] = (),
) -> InvocationDiagnosticRouting:
    """Create an explicit scoped diagnostic routing context."""

    return InvocationDiagnosticRouting(
        invocation_id=invocation_id,
        options=DiagnosticRoutingOptions(
            host=diagnostic_host(),
            debug_console=debug,
            use_color=use_color,
            project_roots=project_roots,
        ),
    )
