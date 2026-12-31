"""An asset whose export fails at once and retries after a 4-second wait. A build stopped during
that wait, by Ctrl+C or by its `max_duration`, never calls the export again, even while it still
waits out its cancel grace for the asset."""

import os
from pathlib import Path

from sqlbuild.assets import asset
from sqlbuild.retries import RetryPolicy


@asset(
    description="Exports staged orders, retrying a refused export after a wait.",
    retry=RetryPolicy(max_attempts=3, initial_delay_seconds=4, jitter=False),
)
def backoff_stopped_export(ctx):
    """Count this call in `$BACKOFF_EXPORT_DIR/calls`, then fail."""
    calls = Path(os.environ["BACKOFF_EXPORT_DIR"]) / "calls"
    count = int(calls.read_text()) if calls.exists() else 0
    calls.write_text(str(count + 1))
    raise ValueError("the export endpoint refused the orders")
