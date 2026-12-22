"""A discover function's `Discovered` return value as the JSON SQLBuild saves in the snapshot."""

from __future__ import annotations

from collections.abc import Callable

from dagnet.python_nodes.exceptions import PythonNodeDiscoveryError as DeclarationError
from dagnet.python_nodes.main.discovered_result_json import discovered_result_json as serialize

from sqlbuild._native import PythonNodeDiscoveryError


def discovered_result_json(
    *,
    returned: object,
    functions: tuple[Callable[..., object], ...],
    provider_names: frozenset[str],
) -> str:
    """`returned` as JSON, each item's args checked against every `for_each` asset function."""

    try:
        return serialize(returned=returned, functions=functions, provider_names=provider_names)
    except DeclarationError as error:
        raise PythonNodeDiscoveryError(str(error)) from error
