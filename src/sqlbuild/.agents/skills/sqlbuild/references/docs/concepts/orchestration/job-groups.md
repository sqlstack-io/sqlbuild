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
`targets`, `owner`, `overlap`, `job_concurrency_limits`, `schedule`, and `[retry]` keys as a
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
its own build.

### Backfilling a group

A group run with a cursor window, a backfill, runs every member in that window. Its retries and
reruns keep the window.

The request is refused before the run starts when no member selects a node that can take the
window: a [cursor model](../incremental.md#explicit-cursor-windows), a loader with
`cursor_column`, or a Python asset or check, which can read the window at run time. Run the group
without a window instead.

### Running part of a group

A group run with `select` or `exclude` (on the Plan page, a command such as
`sqb build --select job_group:<group>,tag:finance`) is one run of the group that builds only the
nodes the filter keeps:

- Each member builds only its own nodes the filter keeps, with its own settings, as a filtered
  [job](jobs.md) run does. Nodes the filter leaves out don't run; the
  nodes that run read what is already in the warehouse.
- A member the filter keeps no node of isn't in the run. It is neither skipped nor blocked, and it
  doesn't change the group's outcome.
- Members wait for each other as in a full run of the group, including through members left out:
  in `A → B → C`, a filter that keeps nodes of `A` and `C` only still starts `C` after `A`.
- `+` and other graph operators expand first, then stop at the group's nodes.
- `on_failure` applies between the members in the run. Retrying a member, or rerunning the run,
  keeps the filter.
- A filter that keeps none of the group's nodes is refused.

Only manual and API runs take a filter; schedules and sensors always run the whole group. The Plan
page plans a filtered group member by member and runs exactly that plan.

Once a group run has ended, its page's **Rerun failed** menu offers these choices. Each shows how
many nodes it reruns and starts once you confirm. For a run with a full refresh or a cursor window,
it opens the Plan page with that instead, so you review it first.

| Choice | Runs |
|--------|------|
| Rerun what didn't succeed + downstream | A new run of the group filtered by `failed:<run>+,run:<run>`: each member's failed, cancelled and skipped nodes and what depends on them, in member order, including nodes that succeeded downstream of a failure, such as those of a member with `on_failure = "run"`. It is listed as a rerun of the ended run, which keeps its outcome. |
| Rerun just what didn't succeed | The same filter with `--exclude` naming the nodes that succeeded downstream. Offered when there are some. Sensors see it as a `FILTERED` run. |
| Rerun the whole run | A full run of the group. |

What the ad-hoc dry run reports depends on the selection:

| Selection | Dry run |
|-----------|---------|
| One group, optionally filtered, such as `job_group:<group>` or `orders,job_group:<group>` | Plans each member as the group run builds it, with `launchable: false` and the `S028` refusal as the launching permission's `reason`; launch it as a run of the group. If a member can't be planned, the dry run reports that member's error instead. |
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
| `not_before` | none (default) | Set per member: the earliest time of day the member starts, however early the jobs it reads from finish |
| `wait_for = { exclude = [...] }` | none (default) | Set per member: members it reads from but doesn't wait for |

`[dependencies.<job>]` overrides `on_failure` for one member inside this group, and holds the
settings that only apply per member.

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
- The member still needs a free job concurrency limit slot to start.

### Holding a member until a time

Set `not_before` on a member that must not start before a time of day, such as an export a partner
collects after midnight:

```toml
schedule = { cron = "0 21 * * *", timezone = "Europe/London" }

[dependencies.partner_export_job]
not_before = "01:30"
```

In a group run that its schedule or a sensor starts, the member starts once the jobs it reads from
have finished and it is past the first `01:30` after the time the run was due. Until then, the run
page lists it as waiting until that time.

- `not_before` takes a time of day like `start_by`, with the same time zone and clock-change rules,
  and works under any `on_failure`.
- Anything someone starts by hand ignores `not_before`, as it ignores `start_by`. An automatic retry
  of the run, or of a member the schedule or sensor started, keeps the time.
- When a job the member reads from fails, is cancelled or is skipped, the member stops waiting for
  the time and its `on_failure` applies at once.
- With `start_by` as well, `not_before` must come first on every night: a `not_before` later than
  the deadline fails `sqb compile`.

### Reading a member without waiting for it

A member reads a node another member builds, but needs only what that member last built, such as a
slowly changing lookup. List that member under `wait_for = { exclude = [...] }`:

```toml
[dependencies.orders_job]
wait_for = { exclude = ["inventory_job"] }
```

`orders_job` no longer waits for `inventory_job` and reads whatever `inventory_job` has committed when
it starts. How `inventory_job` ends doesn't affect it. The group still runs `inventory_job`, and every
other member that reads from it still waits for it.

- Each excluded job must be another member of the group that the member reads from. A job it doesn't
  read from fails `sqb compile`, as does one it still waits for through another member it waits
  for; exclude that member too, or keep waiting.
- When the member starts, its run records each excluded member's attempt and status at that moment,
  so its run page shows what it read without waiting.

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
  statements first; its run process gets 60 seconds to exit before it is killed.
- **Force cancel:** while a member's cancel is under way, **Force cancel** (`"force": true`, or
  `sqb admin cancel-run --force`) kills its run process at once. The member ends `cancelled`, its reason
  says the cancel was forced, and its write claims are released only after the run process has exited. A force without a cancel in
  progress is refused.
- **Member retries:** a member's own `[retry]` runs inside the group run before downstream
  `on_failure` applies, while the group keeps its job concurrency limit slots. Sensors and alerts see only the
  member's final attempt.
- **Manual member retry:** while a group run is active, someone with `run.rerun` can retry an ended
  or running member (`POST /api/control/runs/retry-member` with `scope`: `unfinished_nodes` or
  `whole_job`). A running member is cancelled first, which also needs `run.cancel`, and its
  downstream members wait for the new attempt instead of being skipped; `unfinished_nodes` then
  builds the nodes it hadn't built. On success, it also resumes downstream members blocked by that
  failure (requiring `run.rerun` on each resumed member).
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
- A member that starts on a newer snapshot builds what its job selects there, so a node that
  snapshot adds to the job is built in the same group run.
- A member skips a newer snapshot that removes the job group or member, changes the group's members
  or the order between them, drops a node the member was queued with, needs access the person who
  started the group run doesn't have, or moves the target to another local database file. It starts
  on the newest snapshot that fits. A group run a schedule or sensor started passes the access
  check. A retry starts on the newest snapshot that fits it, which can be one the member skipped.
  When none fits, start a new run of the group or job to get the fix.
- A skip shows in the group run's header (for example `2 jobs kept v20 · v21 removes a job`), in
  its log, and as a `version_skipped` [platform event](server.md#receive-platform-events)
  for webhooks and `platform_event` sensors, sent once per job and snapshot as the member starts.
- If a later member reads a node an earlier member built on an older snapshot that has since
  changed, it still runs and lists the input as a stale read.
