"""Runtime provider entrypoints for other SQLBuild domains."""

from __future__ import annotations

from collections.abc import Callable

from dagnet.provider.classes.container import ProviderContainer
from dagnet.provider.main.runtime import invoke_with_providers as _invoke


def invoke_with_providers(
    *,
    function: Callable[..., object],
    context: object,
    providers: ProviderContainer | None = None,
    supplied_kwargs: dict[str, object] | None = None,
) -> object:
    """Call a Python node function with optional provider injection."""

    return _invoke(
        host_name="SQLBuild",
        function=function,
        context=context,
        providers=providers,
        supplied_kwargs=supplied_kwargs,
    )
