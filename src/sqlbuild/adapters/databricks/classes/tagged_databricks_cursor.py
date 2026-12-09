"""A Databricks cursor that tags each statement with the current SQLBuild attribution."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapters.databricks.constants import QUERY_TAG_PREFIX, QUERY_TAG_VALUE_CHARACTERS
from sqlbuild.runtime.query_tags.main.statement_tags import statement_tags

_QUERY_TAGS_ARGUMENT: str = "query_tags"
_UNPREFIXED_KEYS: frozenset[str] = frozenset({"app"})


class TaggedDatabricksCursor:
    """Pass `query_tags` with every statement unless the caller passed its own."""

    def __init__(self, raw_cursor: Any) -> None:
        object.__setattr__(self, "raw_cursor", raw_cursor)

    def execute(self, operation: str, *args: Any, **kwargs: Any) -> Any:
        result: Any = self.raw_cursor.execute(operation, *args, **_tagged(kwargs=kwargs))
        return self if result is self.raw_cursor else result

    def executemany(self, operation: str, *args: Any, **kwargs: Any) -> Any:
        result: Any = self.raw_cursor.executemany(operation, *args, **_tagged(kwargs=kwargs))
        return self if result is self.raw_cursor else result

    def __setattr__(self, name: str, value: Any) -> None:
        setattr(self.raw_cursor, name, value)

    def __getattr__(self, name: str) -> Any:
        return getattr(self.raw_cursor, name)

    def __enter__(self) -> TaggedDatabricksCursor:
        self.raw_cursor.__enter__()
        return self

    def __exit__(self, *exception: object) -> Any:
        return self.raw_cursor.__exit__(*exception)

    def __iter__(self) -> TaggedDatabricksCursor:
        return self

    def __next__(self) -> Any:
        return next(self.raw_cursor)


def _tagged(*, kwargs: dict[str, Any]) -> dict[str, Any]:
    """The caller's keyword arguments, with SQLBuild's tags unless it passed `query_tags`."""

    return {_QUERY_TAGS_ARGUMENT: _query_tags(), **kwargs}


def _query_tags() -> dict[str, str | None]:
    """String values up to Databricks' 128 characters, so the attempt number travels as text."""

    return {
        key if key in _UNPREFIXED_KEYS else f"{QUERY_TAG_PREFIX}{key}": str(value)[
            :QUERY_TAG_VALUE_CHARACTERS
        ]
        for key, value in statement_tags().items()
    }
