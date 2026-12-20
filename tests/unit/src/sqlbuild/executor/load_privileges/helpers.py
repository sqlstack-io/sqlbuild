"""A fake checking adapter for sink privilege tests."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.adapter.contract.types import LoadPrivilege


class SinkCatalogAdapter:
    """Records each user it connects as; only `readable` users' catalogs can be read."""

    adapter_name: str = "fake"

    def __init__(
        self, *, readable: frozenset[str], lacking: dict[str, tuple[LoadPrivilege, ...]]
    ) -> None:
        self.sessions: dict[str, str] = {user: user for user in readable}
        self.lacking: dict[str, tuple[LoadPrivilege, ...]] = lacking
        self.connected: list[str] = []

    def connect(self, config: dict[str, Any]) -> str:
        self.connected.append(str(config["user"]))
        return self.sessions[str(config["user"])]

    def check_load_privileges(
        self, *, connection: str, destinations: tuple[LoadDestination, ...]
    ) -> tuple[LoadPrivilegeVerdict, ...]:
        del connection
        return tuple(map(self._verdict, destinations))

    def _verdict(self, item: LoadDestination) -> LoadPrivilegeVerdict:
        return LoadPrivilegeVerdict(
            destination=item,
            missing=tuple(
                (privilege, f"table {item.schema}.{item.table}")
                for privilege in self.lacking.get(item.table, ())
            ),
        )

    def close(self, connection: str) -> None:
        del connection
