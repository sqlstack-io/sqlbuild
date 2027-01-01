<!-- generated-by: sqlbuild skills -->

# Sensors

> React to runs, nodes, checks, source freshness, platform events, or external polls.

Online: https://sqlbuild.com/docs/concepts/orchestration/sensors/

## Contents

- Conditions (`when`)
- Return values and options
- Failed ticks and skipping events
- Pausing and turning a sensor back on
- Test a sensor locally

A sensor is a Python function under `orchestration/sensors/` that SQLBuild calls when an event
happens or on a polling interval. It can trigger jobs, send notifications through a provider, or
both. One module declares one sensor, named after the function (or `name="..."`) and ending in
`_sensor`.

```python
# orchestration/sensors/orders/orders_failed_sensor.py
from sqlbuild.orchestration import RunEvent, RunEventKind, RunRequest, SensorContext, run_event, sensor

@sensor(
    description="Alert the orders team and rebuild the export when the nightly orders job fails",
    when=run_event(job="nightly_orders_job", kinds=[RunEventKind.FAILED]),
)
def orders_failed_sensor(ctx: SensorContext[RunEvent], team_chat):
    team_chat.post(f"{ctx.event.job} failed: {ctx.event.error} {ctx.event.url or ''}")
    return RunRequest(job="orders_export_job")
```

Parameters other than `ctx` inject project [providers](../python-nodes/providers.md) by
name. Sensors run in the code location (`sqb location-worker serve` or `sqb dev`).

## Conditions (`when`)

| `when` | Triggered once for | `ctx.event` type and fields |
| --- | --- | --- |
| `run_event(job="...", kinds=[...])` | Each run of the job or group ending in `kinds` (optional `executed_successfully` and, for a group, `scopes`) | `RunEvent`: `id`, `occurred_at`, `job`, `run_id`, `status`, `error`, `failed_nodes`, `failed_checks`, `target`, `url`, `root_failures`, `failed_node_count`, `skipped_node_count`, `upstream_skipped_node_count`, `scope` |
| `node_event(select="...", kinds=[...])` | Each success, failure, or recovery of selected nodes in any run | `NodeEvent`: `id`, `occurred_at`, `run_id`, `job`, `node`, `event`, `target`, `url` |
| `check_event(select="...", kinds=[...])` | Each check, audit, or SQL test failing or warning inside a job, group, or manual build (not standalone `sqb test` / `sqb audit` / `sqb scenario test`) | `CheckEvent`: `id`, `occurred_at`, `run_id`, `job`, `check`, `status`, `target`, `url` |
| `source_new_data(select="...")` | Each new data version of selected sources | `SourceNewDataEvent`: `id`, `occurred_at`, `source`, `data_version`, `target` |
| `source_stale(select="...", after_seconds=...)` | Each source version older than `after_seconds` | `SourceStaleEvent`: `id`, `occurred_at`, `source`, `data_version`, `after_seconds`, `target` |
| `platform_event(kinds=[...])` | Each matching server event (e.g. `PlatformEventKind.RUN_FAILED`) | `PlatformEvent`: `id`, `occurred_at`, `event`, `details` |
| Omitted | Every `minimum_interval_seconds` (polling sensor) | `None`; store state between polls in `ctx.cursor` |

- `kinds` use `RunEventKind` (`SUCCESS`, `WARN`, `FAILED`, `CANCELLED`, `SKIPPED`, `BLOCKED`,
  `COMPLETED`), `NodeEventKind`, `CheckEventKind` (`FAILED`, `WARN`), and `PlatformEventKind` from
  `sqlbuild.orchestration`.
- A `run_event` on a job also fires when that job finishes inside a job group; a `run_event` on the
  group fires once when the whole group ends.
- `RunEvent.scope` (`RunScope`) says what part of its job or group a run ran: `FULL`,
  `RERUN_OF_FAILURES` (its page's **Rerun what didn't succeed + downstream**, or any retry or
  rerun of an unfiltered run), or `FILTERED` (any other filter: a
  [partial job run](jobs.md#running-part-of-a-job) or a
  [filtered group run](job-groups.md#running-part-of-a-group)). A
  `run_event` fires for `FULL` and `RERUN_OF_FAILURES` runs, so a job's sensor never fires for a
  partial run. A group's sensor can pass
  `scopes=[RunScope.FULL, RunScope.RERUN_OF_FAILURES, RunScope.FILTERED]` to fire for filtered runs
  too; `scopes` applies to groups only.
- `ctx.event.url` links to the run in the UI (`None` if the server has no sign-in origin).
- `RunEvent.root_failures` holds `RootFailure` records (`job_key`, `node_key`, `blocked_jobs`,
  `blocked_nodes`, `blocked_node_count`): a group run's first 20 root failures, or for a member
  that ended `BLOCKED`, the ones that held it back. It is empty for other runs, and for a member
  held back only by a cancelled one.
- `PlatformEventKind.RUN_FAILED` and `PlatformEventKind.RUN_BLOCKED` populate `ctx.event.details`
  with the full [`run_failed` payload](server.md#fields-of-run_failed).
  `RUN_BLOCKED` fires once for each member that ends blocked.

### Alert once per root cause

When one member of a group fails, later members end `BLOCKED` rather than `FAILED`. To send one
alert per cause rather than one per member, watch the group's `run_failed` and post each root
failure:

```python
# orchestration/sensors/orders/root_cause_alert_sensor.py
from sqlbuild.orchestration import (
    PlatformEvent,
    PlatformEventKind,
    SensorContext,
    SkipReason,
    platform_event,
    sensor,
)

@sensor(
    description="Post one alert per root cause of a failed job group run",
    when=platform_event(kinds=[PlatformEventKind.RUN_FAILED]),
)
def root_cause_alert_sensor(ctx: SensorContext[PlatformEvent], team_chat):
    failure = ctx.event.details
    if failure["run_kind"] != "job_group":
        return SkipReason("Not a job group run; its job group's alert covers a member")
    for root in failure["root_failures"]:
        held = ", ".join(root["blocked_jobs"]) or "nothing else"
        team_chat.post(
            f"{root['job_key']} failed at {root['node_key'] or 'startup'}; "
            f"held back {held} ({root['blocked_node_count']} nodes) {failure['url'] or ''}"
        )
```

## Return values and options

| Return value | Tick outcome |
| --- | --- |
| `None` | Handled |
| `SkipReason("...")` | Skipped, with reason |
| `RunRequest(job="...")` or a list of them | Started, with links to the runs |
| Raises or exceeds `timeout_seconds` | Failed, with traceback |

`RunRequest` deduplicates per `(job, run_key)`. Event sensors default `run_key` to the event ID;
polling sensors must pass `run_key` explicitly:

```python
# orchestration/sensors/orders/partner_files_sensor.py
from sqlbuild.orchestration import RunRequest, SensorContext, SkipReason, sensor

@sensor(description="Load each new partner order file once", minimum_interval_seconds=300)
def partner_files_sensor(ctx: SensorContext[None], partner_files):
    files = partner_files.list_after(ctx.cursor)
    if not files:
        return SkipReason("No new files")
    ctx.cursor = files[-1].name
    return [RunRequest(job="partner_orders_job", run_key=file.name) for file in files]
```

| Decorator option | Default | Meaning |
| --- | --- | --- |
| `minimum_interval_seconds` | `30` | Poll interval, and retry delay after a failed event tick |
| `timeout_seconds` | `60` | Maximum duration of one tick (up to `600`) |
| `default_status` | `running` | `paused` publishes the sensor disabled |
| `on_resume` | Ask | `catch_up` or `skip`: what turning the paused sensor on does with the events it missed; needs `when` |
| `targets` | All targets | Targets where the sensor runs |

Keep sensor functions short: a code location executes one sensor tick at a time, and long work
belongs in a job started by `RunRequest`. Literal `RunRequest(job="...")` names are verified at
compile time.

## Failed ticks and skipping events

Events are delivered at least once, in order. A failed or timed-out tick leaves its event
undelivered, retries after `minimum_interval_seconds`, blocks later events behind it, and appears
on the Overview's attention list until a tick succeeds. Use `ctx.event.id` to deduplicate side
effects such as chat alerts.

To move past an unhandleable event (requires `sensor.reset_cursor` on every node of the target):

- Use **Skip this event** on the stuck tick in the UI, or run
  `sqb admin change-trigger <TRIGGER_ID> skip-event --event <event-id> --event-id <uuid> --reason "..."`.
- Use **Start over** (`reset-cursor`) to replay every retained event from the start, including
  skipped ones.

## Pausing and turning a sensor back on

A new sensor starts from now: it's never called with an event from before its first publish. A
paused sensor keeps its place, and the events that arrive while it's paused wait for it. When you
turn it back on, choose what happens to them:

- **Catch up** calls the sensor with each missed event once, in order.
- **Skip** starts the sensor from now. It's never called with a missed event, including the event
  of a tick that was still running when you paused it. Choosing skip needs `sensor.reset_cursor`
  as well as `trigger.toggle` on every node of the target.

```bash
sqb admin change-trigger <TRIGGER_ID> enable --skip --event-id <uuid> --reason "Feed replayed by hand"
```

| How it's turned on | Missed events |
| --- | --- |
| `enable` or `reset-default` | `--catch-up` or `--skip` if given, else `on_resume`; with neither, it isn't turned on and the error says how many events wait |
| A deploy changes `default_status` to `running` | `on_resume`, else skip |

Turning several triggers on at once is all or nothing: if one sensor needs a choice, none of them
changes, and the error lists each sensor that needs one.

A sensor with no missed events turns on without a choice. One with too many waiting events to count
needs a choice, as if it had missed some. A polling sensor has no events, so
`on_resume` on one fails to compile. **Start over** (`reset-cursor`) replays every retained event.

## Test a sensor locally

Call your local sensor code against a real event from the server or `sqb dev` without starting runs
or recording ticks:

```bash
sqb sensor try orders_failed_sensor --latest --server https://control.example.com --location-id <uuid>
```

See [`sqb sensor try`](../../cli/sensor.md) for all flags and exit codes.
