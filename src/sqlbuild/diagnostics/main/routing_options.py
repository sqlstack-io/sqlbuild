"""Shared compute and console routing options."""

from __future__ import annotations

from dagnet.diagnostics.models import DiagnosticRoutingOptions

from sqlbuild.diagnostics.main._host import diagnostic_host


def routing_options(
    *, debug: bool, use_color: bool, project_roots: tuple[str, ...]
) -> DiagnosticRoutingOptions:
    """Use the same SQL privacy policy with and without compute capture."""
    return DiagnosticRoutingOptions(
        host=diagnostic_host(),
        debug_console=debug,
        use_color=use_color,
        project_roots=project_roots,
    )
