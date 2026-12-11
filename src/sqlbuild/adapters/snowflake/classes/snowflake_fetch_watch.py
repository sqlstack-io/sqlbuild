"""Watch over a Snowflake connector's requests that notes when a statement may have reached it."""

from typing import Any

from sqlbuild.adapters.snowflake.constants import QUERY_REQUEST_PATH


class SnowflakeFetchWatch:
    """Wraps a connector's `rest`, noting whether the statement since a reset may have run."""

    def __init__(self, rest: Any) -> None:
        self.fetch: Any = rest.fetch
        self.request_exec: Any = rest._request_exec
        self.reached: bool = False
        """Whether Snowflake named a query, or the statement was sent more than once."""
        self.query_requests: int = 0
        rest.fetch = self.watched_fetch
        rest._request_exec = self.watched_request_exec

    def reset(self) -> None:
        """Start watching a new statement."""

        self.reached = False
        self.query_requests = 0

    def watched_fetch(self, *args: Any, **kwargs: Any) -> Any:
        response: Any = self.fetch(*args, **kwargs)
        data: Any = response.get("data") if isinstance(response, dict) else None
        self.reached = self.reached or (isinstance(data, dict) and bool(data.get("queryId")))
        return response

    def watched_request_exec(self, *args: Any, **kwargs: Any) -> Any:
        self.query_requests += QUERY_REQUEST_PATH in str(kwargs.get("full_url", ""))
        self.reached = self.reached or self.query_requests > 1
        return self.request_exec(*args, **kwargs)
