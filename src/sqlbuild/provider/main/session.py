"""Provider session entrypoint for other SQLBuild domains."""

from __future__ import annotations

from dagnet.provider.classes.session import ProviderSession
from dagnet.provider.main.session import build_provider_session as _build_provider_session
from dagnet.provider.models import DiscoveredProvider as ProviderDefinition

from sqlbuild._native import (
    DiscoveredProvider,
    EventExporterCommandScope,
    current_event_exporter_command_scope,
)


def _command_session() -> ProviderSession | None:
    scope: EventExporterCommandScope | None = current_event_exporter_command_scope()
    return None if scope is None else scope.provider_session


def build_provider_session(
    *,
    discovered_providers: tuple[DiscoveredProvider, ...],
    setup_context: object | None = None,
    allow_shared: bool = True,
) -> ProviderSession:
    """Share the command's providers when discovery matches the active exporter scope."""

    return _build_provider_session(
        discovered_providers=tuple(
            ProviderDefinition(name=p.name, provider_class=p.provider_class)
            for p in discovered_providers
        ),
        setup_context=setup_context,
        allow_shared=allow_shared,
        current_session=_command_session,
    )
