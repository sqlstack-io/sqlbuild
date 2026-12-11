"""Snowflake connection wrapper with statement telemetry."""

import logging
from typing import Any

from sqlbuild.adapters.snowflake._helpers.session_context import (
    leading_words,
    may_switch_session_database,
)
from sqlbuild.adapters.snowflake.classes.snowflake_active_statements import (
    SnowflakeActiveStatements,
)
from sqlbuild.adapters.snowflake.classes.snowflake_cursor import _SnowflakeCursor
from sqlbuild.adapters.snowflake.classes.snowflake_fetch_watch import SnowflakeFetchWatch
from sqlbuild.adapters.snowflake.constants import (
    CREATE_WORD,
    CURRENT_DATABASE_ATTRIBUTE,
    SESSION_STATE_PREFIXES,
    SESSION_STATE_WORDS,
    TEMPORARY_OBJECT_WORDS,
    TRANSACTION_END_WORDS,
    TRANSACTION_START_WORDS,
)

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
        self.transaction_open: bool = False
        self.session_changed: bool = False
        """Whether the session holds settings or objects that a new login wouldn't have."""
        self._watch_statements(raw_connection)

    def execute(self, sql: str, *, statement_params: dict[str, str] | None = None) -> Any:
        if self.fetch_watch is not None:
            self.fetch_watch.reset()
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

    def reopenable(self, sql: str) -> bool:
        """Whether `sql` may rerun on a new login: no person, no repeat, no lost session state."""

        words: tuple[str, ...] = leading_words(sql=sql, count=1)
        return (
            self.reopen_config is not None
            and self.fetch_watch is not None
            and not self.fetch_watch.reached
            and not self.transaction_open
            and not self.session_changed
            and not TRANSACTION_END_WORDS.intersection(words)
        )

    def _watch_statements(self, raw_connection: Any) -> None:
        """Watch `raw_connection`'s requests, when its connector makes them the way 4.x does."""

        rest: Any = getattr(raw_connection, "rest", None)
        watchable: bool = callable(getattr(rest, "fetch", None)) and callable(
            getattr(rest, "_request_exec", None)
        )
        self.fetch_watch = SnowflakeFetchWatch(raw_connection.rest) if watchable else None

    def _note_session_state(self, *, sql: str) -> None:
        """Track the transaction and session state `sql` may have left on this login."""

        words: tuple[str, ...] = leading_words(sql=sql, count=5)
        first: str = words[0] if words else ""
        self.transaction_open = (self.transaction_open or first in TRANSACTION_START_WORDS) and (
            first not in TRANSACTION_END_WORDS
        )
        self.session_changed = (
            self.session_changed
            or not words
            or first in SESSION_STATE_WORDS
            or words[:2] in SESSION_STATE_PREFIXES
            or (first == CREATE_WORD and bool(TEMPORARY_OBJECT_WORDS.intersection(words)))
        )

    def cursor(self) -> _SnowflakeCursor:
        return _SnowflakeCursor(
            self.raw_connection.cursor(),
            on_executed=self._forget_changed_session_context,
            statements=self.active_statements,
            session_query_tag=self.session_query_tag,
        )

    def _forget_changed_session_context(self, *, sql: str) -> None:
        """Drop the remembered session database once a statement may have switched it."""

        self._note_session_state(sql=sql)
        if may_switch_session_database(sql):
            _ = self.__dict__.pop(CURRENT_DATABASE_ATTRIBUTE, None)
