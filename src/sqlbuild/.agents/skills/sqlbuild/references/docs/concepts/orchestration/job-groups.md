<!-- generated-by: sqlbuild skills -->

# Job groups

> Run dependent jobs as one coordinated run with failure policies and version pinning.

Online: https://sqlbuild.com/docs/concepts/orchestration/job-groups/

## Contents

- Dependency ordering
- Failure handling
- Version pinning

A job group runs several jobs together in dependency order. Write one `.toml` file per group under
`orchestration/job_groups/`, with a name ending in `_job_group`:

```toml
# orchestration/job_groups/daily_orders_job_group.toml
name = "daily_orders_job_group"
description = "Stage orders, then build the marts"
jobs = ["staging_orders_job", "orders_marts_job"]
schedule = { cron = "0 3 * * *", timezone = "UTC" }
```

A group accepts `name`, `description`, `jobs`, `pin_version`, `[dependencies]`, and the same
`targets`, `owner`, `overlap`, `pools`, `schedule`, and `[retry]` keys as a
[job](jobs.md). Members must be build jobs (never other groups, clone
jobs, or janitor jobs).

## Dependency ordering

Each node is built by exactly one member. A model, seed, snapshot, load, Python asset, loader or
managed source that two members select, after their `exclude`, fails `sqb compile` with `D017`,
which lists every such node with the selector term that makes each member select it, such as
`tag:finance` or `+orders`. A tag a model inherits from `[defaults]` or `[path_defaults]` names the
table it comes from. Functions don't count: they are built for whichever member needs them, or,
under `build_functions = false`, by the [functions job](../functions.md#functions-in-a-build)
that other members wait for. A
member that selects a managed source counts as building it even with `load_sources = false`. To
fix an overlap, give each node one job-selecting tag, add the node to the other members'
`exclude`, or give seeds and shared upstream nodes their own job.

A member job waits for another member when it reads a node that member builds, directly or through
unselected nodes (such as a source between a loader job and models). It waits only for the nearest
upstream member(s). Dependency cycles between members fail `sqb compile` with `D017`.

In a scheduled or triggered group run, each member runs as its own build, so members can differ
on node-scoped settings such as `warehouse`. All members declared together on a target must agree on `vars` and `changed`
(which affect compiled SQL); otherwise compilation fails with `D017`.

Locally, `sqb build --select job_group:<group>` and `sqb plan --select job_group:<group>` build every member
as one build. There, two members that both name one function and give it different values fail
with `S027`; name the function in one member only, or build the members one at a time.

On the server, an ad-hoc build whose selection resolves to a job group is refused with `S028`,
however the group is named: `job_group:<group>`, the bare group name, or a `job_group:` pattern. Run the group
instead: its **Run**, or `POST /api/control/runs` with the group as `job_key`, builds each member as
its own build. A group run always runs the whole group, so a run request that narrows it with
`select` or `exclude` is refused. To run one member on its own, run its job with
`sqb build --select job:<job>`. On the Plan page, a command that narrows a group keeps **Run**
disabled and shows the refusal; when it narrows the group to one job, such as
`job_group:<group>,job:<job>`, the page offers that job's own command.

What the ad-hoc dry run reports depends on the selection:

| Selection | Dry run |
|-----------|---------|
| One group, optionally narrowed, such as `job_group:<group>` or `orders,job_group:<group>` | Plans each member as the group run builds it, with `launchable: false` and the `S028` refusal as the launching permission's `reason`. If a member can't be planned, the dry run reports that member's error instead. |
| Several groups, a group beside other selectors such as `job_group:<group> customers`, or a group expanded with `+` | Fails with `S028`. |

The Web UI's Plan page plans one group member by member, so it never fails with `S027`.

## Failure handling

`[dependencies]` controls how downstream members react when an upstream member fails:

```toml
# orchestration/job_groups/nightly_job_group.toml
name = "nightly_job_group"
description = "Orders, inventory and the partner export"
jobs = ["orders_job", "inventory_job", "partner_export_job"]
schedule = { cron = "0 21 * * *", timezone = "UTC" }

[dependencies]
wait_for = "job"
on_failure = "partial"

[dependencies.partner_export_job]
on_failure = "skip"
```

| Setting | Value | Meaning |
| --- | --- | --- |
| `wait_for` | `job` (default) | A member starts once the jobs it reads from finish |
| `on_failure` | `partial` (default) | Build unaffected nodes; skip nodes downstream of failed ones |
| | `skip` | Do not run the member; mark it and all its nodes `skipped` |
| | `run` | Run every node of the member regardless |
| `start_by` | none (default) | Set per member: the time of day the member starts even if the jobs it reads from still run |

`[dependencies.<job>]` overrides `on_failure` for one member inside this group.

### Starting a member by a deadline

Set `start_by` on a member that must start by a time of day, even when a job it reads from is still
running:

```toml
schedule = { cron = "0 21 * * *", timezone = "Europe/London" }

[dependencies.partner_export_job]
on_failure = "run"
start_by = "02:00"
```

In a group run that its schedule or a sensor starts, the member starts at the first `02:00` after the
time the run was due, and reads what the jobs it reads from have committed so far. Those jobs keep
running, and every other member still waits for them.

- `start_by` is a time of day, such as `"02:00"`. Add a time zone to read it in another zone, such as
  `"02:00 America/New_York"`. Without one, it is read in the zone of the group's `schedule`, and a
  group without a schedule fails `sqb compile`.
- Anything someone starts by hand ignores `start_by`, so the member waits for the jobs it reads from
  as usual. That covers a group run, a rerun of one, and a retry of the member inside a scheduled or
  sensor run, along with its automatic retries. An automatic retry of the run, or of a member the
  schedule or sensor started, keeps that run's deadline.
- On a night the clocks change, `start_by` follows the same rule as a cron `schedule`: a time that
  occurs twice counts the second time, and a time the clocks skip counts the moment they skip it.
- It needs `on_failure = "run"` for that member, set on the member or for the whole group. Any other
  policy fails `sqb compile`, naming the member.
- A member whose upstream jobs end before the deadline starts as usual.
- The member still needs a free pool slot to start.

### Member outcomes, retries, and cancellation

- **`skipped`:** raises no failure alert and fires `run_event` sensors with `RunEventKind.SKIPPED`.
  Downstream members treat it as a failure.
- **`blocked`:** a member that skipped nodes only because an upstream member failed ends `blocked`
  (not retried, no failure alert, fires `RunEventKind.BLOCKED`). If the member also fails on its own,
  it ends `failed`.
- **`cancelled`:** cancelling a queued or running member (**Cancel job** in the member's panel,
  `POST /api/control/runs/cancel-member` or `sqb admin cancel-run`, requiring `run.cancel`) ends it
  `cancelled`, triggers downstream `skip` / `blocked` handling in every `on_failure` mode (including
  `run`), and ends the group `cancelled` unless another member failed. A running member stops its
  statements first; its worker gets 60 seconds to exit before it is killed.
- **Force cancel:** while a member's cancel is under way, **Force cancel** (`"force": true`, or
  `sqb admin cancel-run --force`) kills its worker at once. The member ends `cancelled`, its reason
  says the cancel was forced, and its write claims are released only after the worker has exited. A force without a cancel in
  progress is refused.
- **Member retries:** a member's own `[retry]` runs inside the group run before downstream
  `on_failure` applies, while the group keeps its pool slots. Sensors and alerts see only the
  member's final attempt.
- **Manual member retry:** while a group run is active, someone with `run.rerun` can retry an ended
  member (`POST /api/control/runs/retry-member` with `scope`: `unfinished_nodes` or `whole_job`). On
  success, it also resumes downstream members blocked by that failure (requiring `run.rerun` on each
  resumed member).
- **Group retries:** a group's own `[retry]` runs as a final sweep after a `failed` group run ends,
  queuing one linked rerun of all failed, cancelled, skipped, and unreached nodes.

## Version pinning

By default (`pin_version = false`), each member starts on the newest compatible published snapshot,
so a fix published mid-group reaches members that have not started yet. Set `pin_version = true` to
run every member on the snapshot the group run started on:

```toml
name = "daily_orders_job_group"
description = "Stage orders, then build the marts"
jobs = ["staging_orders_job", "orders_marts_job"]
pin_version = true
```

| `pin_version` | Snapshot each member uses |
| --- | --- |
| `false` (default) | Newest published snapshot that can run the member when it starts |
| `true` | The snapshot the group run started on |

- A running member finishes on its snapshot; a retry starts on the newest compatible snapshot.
- A member skips a newer snapshot that removes the job group or member, drops a queued node, widens
  what the job writes or replays, or moves the target to another local database file, and starts
  on the newest snapshot that fits. A retry starts on the
  newest snapshot that fits it, which can be one the member skipped. When none fits, start a new run
  of the group or job to get the fix.
- A skip shows in the group run's header (for example `2 jobs kept v20 · v21 writes more`), in
  its log, and as a `version_skipped` [platform event](server.md#receive-platform-events)
  for webhooks and `platform_event` sensors, sent once per job and snapshot as the member starts.
- If a later member reads a node an earlier member built on an older snapshot that has since
  changed, it still runs and lists the input as a stale read.
