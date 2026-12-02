import os
import time
from pathlib import Path

from python.nodes.orders_ready.asset import orders_ready

from sqlbuild.assets import asset


@asset(depends_on=orders_ready)
def hold(ctx):
    """Keeps the group run going until the test writes the file RERUN_FIXTURE_GATE names."""
    gate = Path(os.environ["RERUN_FIXTURE_GATE"])
    ctx.log.info("hold: waiting for the test to release it")
    print("hold: printed while held", flush=True)
    deadline = time.monotonic() + 300
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"{gate} was never written")
        time.sleep(0.2)
    return ctx.result(metadata={"released": True})
