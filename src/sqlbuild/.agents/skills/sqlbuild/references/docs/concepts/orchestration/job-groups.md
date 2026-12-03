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

A member job waits for another member when it reads a node that member builds, directly or through
unselected nodes (such as a source between a loader job and models). It waits only for the nearest
upstream member(s) and never waits on another member that builds the same node. Dependency cycles
between members fail `sqb compile` with `D017`.

Give seeds and shared upstream nodes their own job so downstream members wait only on that job.

Each member runs as its own build, so members can differ on node-scoped settings, but all members
declared together on a target must agree on `vars` and `changed` (which affect compiled SQL);
otherwise compilation fails with `D017`.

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

`[dependencies.<job>]` overrides `on_failure` for one member inside this group.

### Member outcomes, retries, and cancellation

- **`skipped`:** raises no failure alert and fires `run_event` sensors with `RunEventKind.SKIPPED`.
  Downstream members treat it as a failure.
- **`blocked`:** a member that skipped nodes only because an upstream member failed ends `blocked`
  (not retried, no failure alert, fires `RunEventKind.BLOCKED`). If the member also fails on its own,
  it ends `failed`.
- **`cancelled`:** cancelling a queued or running member (`POST /api/control/runs/cancel-member` or
  `sqb admin cancel-run`, requiring `run.cancel`) ends it `cancelled`, triggers downstream `skip` /
  `blocked` handling in every `on_failure` mode (including `run`), and ends the group `cancelled`
  unless another member failed.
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
- A member skips a newer snapshot that removes the group or member, drops a queued node, or widens
  what the job writes or replays, and starts on the newest snapshot that fits. A retry starts on the
  newest snapshot that fits it, which can be one the member skipped. When none fits, start a new run
  of the group or job to get the fix.
- A skip shows in the group run's header (for example `2 jobs stayed behind · v21 writes more`), in
  its log, and as a `version_skipped` [platform event](server.md#receive-platform-events)
  for webhooks and `platform_event` sensors, sent once per job and snapshot as the member starts.
- If a later member reads a node an earlier member built on an older snapshot that has since
  changed, it still runs and lists the input as a stale read.
