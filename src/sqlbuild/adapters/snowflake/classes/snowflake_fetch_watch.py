"""Watch over a Snowflake connector's requests that notes when Snowflake accepts a statement."""

from typing import Any


class SnowflakeFetchWatch:
    """The connector's `rest.fetch`, noting each response that names a query."""

    def __init__(self, fetch: Any) -> None:
        self.fetch: Any = fetch
        self.reached: bool = False
        """Whether a response since the last reset named a query, so a statement may have run."""

    def __call__(self, *args: Any, **kwargs: Any) -> Any:
        response: Any = self.fetch(*args, **kwargs)
        data: Any = response.get("data") if isinstance(response, dict) else None
        self.reached = self.reached or (isinstance(data, dict) and bool(data.get("queryId")))
        return response
