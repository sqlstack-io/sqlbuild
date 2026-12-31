"""An asset that fails its first runs, as a briefly unavailable export target would."""

import os
from pathlib import Path

from sqlbuild.assets import asset


@asset()
def flaky_export(ctx):
    """Count this run in `$FLAKY_EXPORT_DIR/asset_runs`, failing its first `asset_failures` runs."""
    folder = Path(os.environ["FLAKY_EXPORT_DIR"])
    runs = folder / "asset_runs"
    count = int(runs.read_text()) if runs.exists() else 0
    runs.write_text(str(count + 1))
    if count < int((folder / "asset_failures").read_text()):
        raise ValueError(f"export target unavailable on run {count + 1}")
    return 1
