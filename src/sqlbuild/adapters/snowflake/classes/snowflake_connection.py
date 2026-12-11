"""Snowflake connection wrapper with statement telemetry."""

import logging
from typing import Any

from sqlbuild.adapters.snowflake._helpers.session_context import may_switch_session_database
from sqlbuild.adapters.snowflake.classes.snowflake_active_statements import (
    SnowflakeActiveStatements,
)
from sqlbuild.adapters.snowflake.classes.snowflake_cursor import _SnowflakeCursor
from sqlbuild.adapters.snowflake.classes.snowflake_fetch_watch import SnowflakeFetchWatch
from sqlbuild.adapters.snowflake.constants import CURRENT_DATABASE_ATTRIBUTE

_LOGGER: logging.Logger = logging.getLogger("sqlbuild.adapter.snowflake")


class _SnowflakeConnection:
    """Small wrapper exposing a DuckDB-like execute method for base adapter helpers."""

    def __init__(
        self,
        raw_connection: Any,
        *,
        session_query_tag: str | None = None,
        reopen_config: dict[str, Any] | None = None,
    ) -> None:
        self.raw_connection: Any = raw_connection
        self.session_query_tag: str | None = session_query_tag
        self.active_statements: SnowflakeActiveStatements = SnowflakeActiveStatements()
        self.reopen_config: dict[str, Any] | None = reopen_config
        """The settings that open this login again, `None` when reopening it needs a person."""
        self.fetch_watch: SnowflakeFetchWatch | None = None
        """Notes whether Snowflake took the last `execute`, `None` when the connector can't say."""
        self._watch_statements(raw_connection)

    def execute(self, sql: str, *, statement_params: dict[str, str] | None = None) -> Any:
        if self.fetch_watch is not None:
            self.fetch_watch.reached = False
        kwargs: dict[str, object] = {}
        if statement_params is not None:
            kwargs["_statement_params"] = statement_params
        return self.cursor().execute(sql, **kwargs)

    def close(self) -> None:
        self.raw_connection.close()

    def reopened(self, raw_connection: Any) -> None:
        """Run on `raw_connection` from now on, closing the one whose login expired."""

        expired: Any = self.raw_connection
        self.raw_connection = raw_connection
        _ = self.__dict__.pop(CURRENT_DATABASE_ATTRIBUTE, None)
        self._watch_statements(raw_connection)
        try:
            expired.close()
        except Exception as error:  # noqa: BLE001 - an expired login may refuse its own close
            _LOGGER.debug("closing the Snowflake connection whose login expired failed: %s", error)

    def _watch_statements(self, raw_connection: Any) -> None:
        """Watch `raw_connection`'s requests, when its connector makes them through `rest.fetch`."""

        if not callable(getattr(getattr(raw_connection, "rest", None), "fetch", None)):
            self.fetch_watch = None
            return
        rest: Any = raw_connection.rest
        self.fetch_watch = SnowflakeFetchWatch(rest.fetch)
        rest.fetch = self.fetch_watch

    def cursor(self) -> _SnowflakeCursor:
        return _SnowflakeCursor(
            self.raw_connection.cursor(),
            on_executed=self._forget_changed_session_context,
            statements=self.active_statements,
            session_query_tag=self.session_query_tag,
        )

    def _forget_changed_session_context(self, *, sql: str) -> None:
        """Drop the remembered session database once a statement may have switched it."""

        if may_switch_session_database(sql):
            _ = self.__dict__.pop(CURRENT_DATABASE_ATTRIBUTE, None)
