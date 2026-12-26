"""Find the review schemas a synced copy's markers say an earlier run left behind."""

from __future__ import annotations

from datetime import datetime, timedelta

from sqlbuild._native import FingerprintSet
from sqlbuild.executor.review._helpers.marker import outlived, review_schemas_marked_in
from sqlbuild.executor.review.models import LeftoverReviewSchema


def marked_leftover_review_schemas(
    *, fingerprints: FingerprintSet, now: datetime, max_age: timedelta
) -> tuple[LeftoverReviewSchema, ...]:
    """Marked review schemas older than `max_age`; only a run sees whether each still exists."""

    return outlived(
        leftovers=review_schemas_marked_in(fingerprints=fingerprints), now=now, max_age=max_age
    )
