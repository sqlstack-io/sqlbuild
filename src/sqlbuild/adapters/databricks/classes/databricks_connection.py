"""Databricks connection wrapper."""

import math
import threading
from collections.abc import Callable
from typing import Any
from urllib.parse import quote

from dagnet.runtime.execution_limits.classes.item_deadline import ItemDeadline
from dagnet.runtime.execution_limits.main.current_execution_deadline import (
    current_execution_deadline,
)
from dagnet.runtime.execution_limits.models import ExecutionDeadline

from sqlbuild.adapter.contract.classes.observed_cursor import ObservedCursor
from sqlbuild.adapter.contract.exceptions import RunStatementsUnconfirmedError
from sqlbuild.adapters.databricks.classes.tagged_databricks_cursor import TaggedDatabricksCursor
from sqlbuild.adapters.databricks.constants import (
    CANCEL_STATEMENT_PATH,
    CLUSTER_HISTORY_MESSAGE,
    NOT_FOUND_STATUS,
    QUERY_HISTORY_PAGE_SIZE,
    QUERY_HISTORY_PATH,
    QUERY_TAG_VALUE_CHARACTERS,
    REST_TIMEOUT_SECONDS,
    RUN_QUERY_TAG_KEY,
    UNFINISHED_QUERY_STATUSES,
    VOLUME_DIRECTORY_PATH,
    WAREHOUSE_HTTP_PATH_PREFIXES,
)

_MAX_STATEMENT_TIMEOUT_SECONDS: int = 172_800


class _DatabricksConnection:
    """Small wrapper exposing a generic execute method for adapter helpers."""

    def __init__(
        self,
        raw_connection: Any,
        *,
        server_hostname: str | None = None,
        token: str | None = None,
        authenticate: Callable[[], dict[str, str]] | None = None,
        http_path: str | None = None,
    ) -> None:
        self.raw_connection: Any = raw_connection
        self._http_path: str | None = http_path
        self._server_hostname: str | None = server_hostname
        self._token: str | None = token
        self._authenticate = authenticate
        self._statement_timeout_set: bool = False
        self._active_cursors: dict[int, Any] = {}
        self._cursors_lock: threading.Lock = threading.Lock()

    @property
    def statement_limit_excludes_queueing(self) -> bool:
        """Whether `STATEMENT_TIMEOUT` binds, without queue time: on a SQL warehouse only."""

        return (self._http_path or "").lstrip("/").startswith(WAREHOUSE_HTTP_PATH_PREFIXES)

    def execute(self, sql: str) -> Any:
        self._apply_statement_timeout()
        cursor: ObservedCursor = self.cursor()
        with self._cursors_lock:
            self._active_cursors[id(cursor.raw_cursor)] = cursor.raw_cursor
        try:
            return cursor.execute(sql)
        finally:
            with self._cursors_lock:
                self._active_cursors.pop(id(cursor.raw_cursor), None)

    def close(self) -> None:
        self.raw_connection.close()

    def run_queries(self, *, run_id: str) -> tuple[str, ...]:
        """IDs of the unfinished statements tagged with run `run_id` that this user can see."""

        if not (self._http_path or "").lstrip("/").startswith(WAREHOUSE_HTTP_PATH_PREFIXES):
            raise RunStatementsUnconfirmedError(CLUSTER_HISTORY_MESSAGE)
        value: str = run_id[:QUERY_TAG_VALUE_CHARACTERS]
        found: list[str] = []
        for status in UNFINISHED_QUERY_STATUSES:
            params: dict[str, object] = {
                "filter_by.statuses": status,
                "max_results": QUERY_HISTORY_PAGE_SIZE,
            }
            while True:
                page: dict[str, Any] = self._rest(
                    method="GET", path=QUERY_HISTORY_PATH, params=params
                ).json()
                found.extend(
                    str(query["query_id"])
                    for query in page.get("res") or ()
                    if _tagged_with_run(query=query, value=value)
                )
                if not page.get("has_next_page") or not page.get("next_page_token"):
                    break
                params = {"page_token": page["next_page_token"]}
        return tuple(dict.fromkeys(found))

    def cancel_statement(self, statement_id: str) -> None:
        """Ask Databricks to cancel one statement, whichever session started it."""

        _ = self._rest(method="POST", path=CANCEL_STATEMENT_PATH.format(statement_id=statement_id))

    def remove_volume_directory(self, path: str) -> None:
        """Delete the empty volume folder `path`; Databricks refuses one that holds anything."""

        import requests

        try:
            _ = self._rest(method="DELETE", path=VOLUME_DIRECTORY_PATH.format(path=quote(path)))
        except requests.HTTPError as error:
            response: Any = error.response
            detail: str = f"{error}: {response.text}" if response is not None else str(error)
            if response is not None and response.status_code == NOT_FOUND_STATUS:
                from databricks.sdk.errors import NotFound

                raise NotFound(detail) from error
            raise requests.HTTPError(detail, response=response) from error

    def _rest(self, *, method: str, path: str, params: dict[str, object] | None = None) -> Any:
        import requests

        if not self._server_hostname or not (self._token or self._authenticate):
            raise RunStatementsUnconfirmedError(
                "this connection has no workspace host and token for the REST API"
            )
        host: str = self._server_hostname.removeprefix("https://").rstrip("/")
        response: Any = requests.request(
            method,
            f"https://{host}{path}",
            headers=self._authenticate()
            if self._authenticate
            else {"Authorization": f"Bearer {self._token}"},
            params=params,
            timeout=REST_TIMEOUT_SECONDS,
        )
        response.raise_for_status()
        return response

    def cursor(self) -> ObservedCursor:
        return ObservedCursor(
            raw_cursor=TaggedDatabricksCursor(self.raw_connection.cursor()), adapter="databricks"
        )

    def cancel_active_statements(self) -> None:
        """Ask Databricks to cancel each statement this connection is running."""

        with self._cursors_lock:
            cursors: list[Any] = list(self._active_cursors.values())
        for raw_cursor in cursors:
            raw_cursor.cancel()

    def _apply_statement_timeout(self) -> None:
        """Bound the next statement by the remaining deadline, or restore the session default."""

        deadline: ExecutionDeadline | ItemDeadline | None = current_execution_deadline()
        if deadline is None:
            if self._statement_timeout_set:
                self._run_setting("RESET STATEMENT_TIMEOUT")
                self._statement_timeout_set = False
            return
        deadline.enforce()
        seconds: int = min(
            _MAX_STATEMENT_TIMEOUT_SECONDS, max(1, math.ceil(deadline.remaining_seconds))
        )
        self._run_setting(f"SET STATEMENT_TIMEOUT = {seconds}")
        self._statement_timeout_set = True

    def _run_setting(self, sql: str) -> None:
        raw_cursor: Any = self.raw_connection.cursor()
        try:
            raw_cursor.execute(sql)
        finally:
            raw_cursor.close()


def _tagged_with_run(*, query: dict[str, Any], value: str) -> bool:
    """Whether a query-history entry carries the run tag with `value`."""

    tags: tuple[dict[str, Any], ...] = tuple(query.get("query_tags") or ())
    return any(tag.get("key") == RUN_QUERY_TAG_KEY and tag.get("value") == value for tag in tags)
