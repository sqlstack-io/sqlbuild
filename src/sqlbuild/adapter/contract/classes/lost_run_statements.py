"""Stop a lost run's warehouse statements before writing the nodes it left running."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

from sqlbuild._native import resolve_target_connection_config
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import RunStatementsCancellation


class LostRunStatements:
    """Each call opens a connection of its own to the target, so no build connection waits."""

    def __init__(
        self, *, adapter: BaseAdapter, discovered_inputs: Any, project_dir: Path, target: str
    ) -> None:
        self._adapter: BaseAdapter = adapter
        self._discovered_inputs: Any = discovered_inputs
        self._project_dir: Path = project_dir
        self._target: str = target

    def user(self) -> str | None:
        """The user the target connects as; `None` when the adapter can't say or can't connect."""

        config: dict[str, object] = self._config()
        try:
            connection: Any = self._adapter.connect(config)
        except Exception:
            return None
        try:
            return self._adapter._warehouse_user(connection=connection)
        finally:
            self._adapter.close(connection)

    def cancel(self, *, run_id: str, principal: str | None, untagged_statements: int) -> str | None:
        """Why run `run_id`'s statements couldn't be confirmed stopped; `None` once they are."""

        try:
            with self._connection() as connection:
                result: RunStatementsCancellation = self._adapter.cancel_run_statements(
                    connection=connection,
                    run_id=run_id,
                    principal=principal,
                    untagged_statements=untagged_statements,
                )
        except Exception as error:
            return f"can't confirm run {run_id}'s statements stopped: {error}"
        unconfirmed: str = result.reason or f"can't confirm run {run_id}'s statements stopped"
        return None if result.confirmed else unconfirmed

    @contextmanager
    def _connection(self) -> Iterator[Any]:
        connection: Any = self._adapter.connect(self._config())
        try:
            yield connection
        finally:
            self._adapter.close(connection)

    def _config(self) -> dict[str, object]:
        return resolve_target_connection_config(
            discovered_inputs=self._discovered_inputs,
            project_dir=self._project_dir,
            target_name=self._target,
        )
