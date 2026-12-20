"""A pre-hook that fails its first runs, as a briefly unavailable warehouse would."""

import os
from pathlib import Path

from sqlbuild.hooks import hook


@hook
def fail_first_runs():
    """Count this run in `$FLAKY_ORDERS_DIR/runs`, failing until `failures` runs have failed."""
    folder = Path(os.environ["FLAKY_ORDERS_DIR"])
    runs = folder / "runs"
    count = int(runs.read_text()) if runs.exists() else 0
    runs.write_text(str(count + 1))
    if count < int((folder / "failures").read_text()):
        raise RuntimeError(f"warehouse unavailable on run {count + 1}")
