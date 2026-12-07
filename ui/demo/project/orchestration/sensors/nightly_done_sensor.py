from sqlbuild.orchestration import (
    RunEvent,
    RunEventKind,
    SensorContext,
    run_event,
    sensor,
)


@sensor(
    description="Tell the data team when the nightly group finishes",
    when=run_event(job="nightly_job_group", kinds=[RunEventKind.SUCCESS]),
)
def nightly_done_sensor(ctx: SensorContext[RunEvent], team_chat):
    team_chat.post(f"{ctx.event.job} finished: {ctx.event.url or ctx.event.run_id}")
