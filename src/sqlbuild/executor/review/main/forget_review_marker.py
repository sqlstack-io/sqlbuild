"""Delete the ownership marker of a review schema `sqb review` dropped."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.review.classes.review_schema_lifecycle import ReviewSchemaLifecycle
from sqlbuild.executor.review.models import ReviewSchemaMarker


def forget_review_marker(
    *,
    adapter: BaseAdapter,
    connection: Any,
    database: str | None,
    schema: str,
    marker_database: str | None,
    marker_schema: str,
    run_id: str,
) -> None:
    """Delete the marker of the review schema this run dropped, so the janitor stops listing it."""

    ReviewSchemaLifecycle.forget(
        adapter=adapter,
        connection=connection,
        marker=ReviewSchemaMarker(
            database=database,
            schema=schema,
            marker_database=marker_database,
            marker_schema=marker_schema,
            run_id=run_id,
        ),
    )
