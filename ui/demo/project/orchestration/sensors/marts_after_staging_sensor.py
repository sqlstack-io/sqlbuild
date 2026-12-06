from sqlbuild.orchestration import (
    RunEvent,
    RunEventKind,
    RunRequest,
    SensorContext,
    run_event,
    sensor,
)


@sensor(
    description="Rebuild the marts whenever staging finishes on its own",
    when=run_event(job="staging_job", kinds=[RunEventKind.SUCCESS]),
    minimum_interval_seconds=60,
)
def marts_after_staging_sensor(ctx: SensorContext[RunEvent]):
    return RunRequest(job="marts_job")
