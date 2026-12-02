import json
import os
from pathlib import Path

from sqlbuild.orchestration import (
    PlatformEvent,
    PlatformEventKind,
    SensorContext,
    platform_event,
    sensor,
)


@sensor(
    description="Keeps each run_failed event it receives beside the test's gate file",
    when=platform_event(kinds=[PlatformEventKind.RUN_FAILED]),
)
def run_failed_sensor(ctx: SensorContext[PlatformEvent]):
    details = ctx.event.details
    gate = Path(os.environ["RERUN_FIXTURE_GATE"])
    (gate.parent / f"run-failed-{details['run_id']}.json").write_text(json.dumps(details))
