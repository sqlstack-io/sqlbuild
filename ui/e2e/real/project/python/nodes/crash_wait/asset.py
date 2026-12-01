import os
import time
from pathlib import Path

from python.nodes.crash_first.asset import crash_first

from sqlbuild.assets import asset


@asset(depends_on=crash_first)
def crash_wait(ctx):
    """Runs until the test has stopped its worker and writes the file RERUN_FIXTURE_GATE names."""
    gate = Path(os.environ["RERUN_FIXTURE_GATE"])
    deadline = time.monotonic() + 300
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"{gate} was never written")
        time.sleep(0.2)
    return ctx.result(metadata={"released": True})
