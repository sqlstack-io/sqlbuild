"""User query-tag scope entrypoint."""

from collections.abc import Iterator
from contextlib import contextmanager

from sqlbuild.runtime.observability.query_tags._helpers.query_tags import (
    user_query_tag_scope as _user_query_tag_scope,
)


@contextmanager
def user_query_tag_scope(*, text: str | None) -> Iterator[str | None]:
    """Put the user's own `query_tag` text on the warehouse statements run inside it."""

    with _user_query_tag_scope(text=text) as installed:
        yield installed
