"""A check on the export that raises, or fails, on its first runs."""

import os
from pathlib import Path

from python.nodes.exports.flaky_export.asset import flaky_export

from sqlbuild.checks import check


@check(depends_on=flaky_export, severity="error")
def flaky_export_ready(ctx):
    """Count this run in `$FLAKY_EXPORT_DIR/check_runs`; early runs end as `check_mode` says."""
    folder = Path(os.environ["FLAKY_EXPORT_DIR"])
    runs = folder / "check_runs"
    count = int(runs.read_text()) if runs.exists() else 0
    runs.write_text(str(count + 1))
    if count < int((folder / "check_failures").read_text()):
        if (folder / "check_mode").read_text() == "fail":
            return ctx.fail(message="export rows are not ready")
        raise ValueError(f"export rows unreadable on run {count + 1}")
    return ctx.pass_()
