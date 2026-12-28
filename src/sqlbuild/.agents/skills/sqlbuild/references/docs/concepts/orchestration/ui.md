<!-- generated-by: sqlbuild skills -->

# Plans and ad-hoc runs

> Preview build plans offline, launch ad-hoc sqb commands, rerun failed nodes, and check flag permissions in the Web UI and control API.

Online: https://sqlbuild.com/docs/concepts/orchestration/ui/

## Contents

- Plan builds
- Run ad-hoc commands
- Rerun past runs
- Permissions for flags and job settings

Preview builds against the server's synced warehouse metadata without waking a warehouse, launch
ad-hoc `sqb` commands, and rerun failed nodes from the [Web UI](../ui.md) or control API.

## Plan builds

Anyone with `view` on every node of a target can preview a `build` command on the Web UI's **Plan**
page (or via `POST /api/control/locations/{location_id}/targets/{target}/plans`).

The Plan page splits a command as a POSIX shell does, so a command pastes unchanged between a terminal
and the page. Quote `--vars` JSON as one word (`--vars '{"day": 7}'`), or set variables one at a time
with `--vars day=7`. After `--vars`, the page lists the project's variables with the value in force
and where it comes from: the project's `[vars]`, the target, or a job's settings. People without
`view.sql` on those nodes see the names without their values.

Plans evaluate against the server's synced copy of warehouse metadata rather than connecting to the
warehouse, so previewing never wakes a suspended warehouse. Items that require a live warehouse check
(source freshness, retention, table types, column-rename support, unbuilt incremental cursors, or
unsynced external sources) are marked `unknown_until_run` and resolved when the actual build runs.

- Plans for commands naming a job include that job's `[settings]`.
- A command whose only selector is `job_group:<group>` or `job_group:<group>,<narrowing>`, or whose
  selectors each name one job, as in `job:orders_job job:inventory_job`, is planned member by
  member, as the group's run builds them: each member gets its own plan, with its own settings and
  warehouse, listed in the group's order. A member counts what the members it waits for build as
  built, so a group whose earlier members haven't run yet on the target still plans. The dry run
  checks each member the same way. Read a member's rows and diffs with the `member` query
  parameter.
- Identical requests reuse a cached plan for up to 10 minutes while the publication and synced copy
  are unchanged; click **Plan again** (or pass `"fresh": true`) for a fresh plan.
- A `clone` or `janitor` plan lists each object its run would touch, with what it would do to it
  (for example `copy` or `archived`). It needs `run.clone` or `run.janitor`, is never reused, and
  changes nothing; the run then touches the objects its own plan names.
- A `clone` or `janitor` plan reads the synced copy too. Its `synced_copy` says when the copy
  synced, and its `unknown_until_run` lists what only the run knows:

  | Plan | Known only when it runs |
  | --- | --- |
  | `clone` | Whether each origin relation exists, its kind, whether it is transient, and the columns of sources outside mirrored schemas |
  | `janitor` | Whether a review schema still exists, whether an old-name view due to drop is still SQLBuild's, whether each archive candidate was read within `keep_in_use`, relation ages the sync doesn't record, and, until every state table has synced once, whether a state table the copy doesn't list has history to prune |

  Pass `"live": true` to plan a clone or janitor against the live warehouse instead; a build's
  plan refuses `live`.
- A clone or janitor job is planned with `job` (`job_key`, plus optional `select` and `exclude`)
  instead of `command`, and the plan runs exactly what launching the job runs, including its
  settings such as `hard_copy`. Opening such a job on the **Plan** page shows this plan.
- You have one unfinished plan per target. Planning the same command again, for example after
  leaving the **Plan** page and coming back, follows that plan while the target's publication is
  unchanged: the response's `request_id` names it. Planning another command replaces it. The replaced
  plan ends with the `plan_replaced` error, whose `replaced_by` names the newer plan's `command` or
  `job`, and the **Plan** page showing it links to the newer plan.
- A plan someone stops waiting for is cancelled. The server cancels an unfinished plan that nobody has
  read for 90 seconds, or 30 seconds after you leave its **Plan** page, unless you come back to it
  first. **Cancel** on the **Plan** page, or `POST .../plans/{request_id}/cancel`, cancels it at once. A
  waiting plan is then never planned, and a plan the location is running stops at its next step. A
  cancelled plan ends with the `plan_cancelled` error and frees its place in the queue.
  Browsers read a hidden tab only about once a minute, so closing one tab while another tab on the
  same plan is hidden can cancel the plan after 30 seconds, and the hidden tab then shows it as
  cancelled.
- A location runs up to `[control] plan_slots` plans at once, 4 by default, so a slow plan doesn't
  hold up a quick one. Plans run in Python runtimes of their own, so connection checks, syncs,
  sensors, and republishing never wait behind them. A plan waiting for a free slot shows how many
  plans are ahead of it. Each slot compiles a publication and prepares its SQL tests during the
  first build plan it runs for it, so that plan takes longer than later plans in the same slot.
- Limits: `build`, `clone`, and `janitor` verbs only, 20 unfinished plans per target, 10-minute
  expiry, 8 MiB max plan size.

## Run ad-hoc commands

People with `run.adhoc` can run `sqb` commands against the current publication from the Web UI's
**Plan** page or via the API:

- Dry run: `POST /api/control/runs/adhoc/check` returns `selection`, `write_set`, `settings`,
  `permissions`, and `launchable` without queuing a run.
- Launch: `POST /api/control/runs/adhoc` with a `reason` and a fresh UUIDv4 or UUIDv7 `run_id`
  (idempotent on `run_id`; UUIDv5 is reserved for server-started runs).

```json
{
  "location_id": "0191f0aa-0000-7000-8000-000000000001",
  "target": "development",
  "command": ["build", "--select", "+orders", "--full-refresh"],
  "priority": 0
}
```

Allowed verbs: `build`, `test`, `audit`, `seed`, `freshness`, `load`, `clone`, and `janitor`
(only `build`, `seed`, `load`, and `clone` acquire per-node write claims).

- **`clone` dry runs** plan from the published version without reading the warehouse and return a
  `note`: relations missing from the origin show when it runs. A `janitor` dry run selects no
  nodes; its plan lists what it would clean up.
- **Ad-hoc janitor floor:** `--retention-days` and `--direct-state-history-versions` can keep more
  than the project's [`[janitor]`](../../cli/janitor.md) settings (or defaults), never less. To clean
  up sooner, update the project and republish.

## Rerun past runs

A `build` whose selectors only reference past runs (`run:`, `failed:`, or `skipped:`) and stays
within their nodes requires only `run.rerun` (granted to Operator) instead of `run.adhoc`:

```json
{ "command": ["build", "--select", "failed:01a1e000-0000-7000-8000-000000000001+,run:01a1e000-0000-7000-8000-000000000001"] }
```

- In the Web UI, **Rerun what didn't succeed + downstream** starts a build of
  `failed:<id>+,run:<id>` (or `failed:<id>` if only audits failed, which reruns those audits
  without rebuilding their models) once you confirm. When nodes downstream of a failure succeeded,
  **Rerun just what didn't succeed** adds `--exclude` with those nodes. Each choice shows how many
  nodes it reruns. A rerun repeats the run's flags: when the run had flags beyond its job's settings,
  such as `--full-refresh`, the choice opens the Plan page with them instead, so you review them first.
- An audit selected with the model it checks runs once, after the model.
- For a failed `clone`, retry failed items with
  `["clone", "--from", "production", "--select", "failed:<id>"]`. A `janitor` run's objects aren't
  project nodes, so rerun the whole janitor instead.
- You can target a run that is still executing; the server snapshots the currently failed or blocked
  nodes and queues the rerun until write claims release.
- A rerun [starts from the run's settings](../selectors.md#starting-from-the-runs-settings),
  and those don't count as added options. Each still needs its own permission, such as
  `run.rewrite_history` for a job's `full_refresh`.
- Adding options such as `--full-refresh`, selecting nodes outside the named runs, targeting an
  ad-hoc, `clone`, or `janitor` run, or using a verb other than `build` requires `run.adhoc`.

## Permissions for flags and job settings

A `build` naming a job freezes and applies that job's `[settings]`, requiring `job.run`, plus
`run.rewrite_history` or `run.load` if the job's settings rewrite history or load sources. A build
that [runs as the job's own run or a group of job runs](jobs.md#a-server-build-that-names-jobs)
also retries with the jobs' `[retry]`; other ad-hoc runs never retry.

| Flags | Verbs | Permission required |
| --- | --- | --- |
| `--select`, `-s`, `--exclude` | All | `run.adhoc` (or `run.rerun` for reruns) |
| `--full-refresh`, `--start-cursor*`, `--end-cursor*`, `--allow-*` | `build` | `run.rewrite_history` |
| `--warehouse` | All | `run.warehouse` (the value names a warehouse of the target on the location) |
| `--vars` | All | `run.vars` |
| `--load`, `--reload`, `load` verb | `build`, `load` | `run.load` |
| `clone` verb (`--from`, `--hard-copy`) | `clone` | `run.clone` on written nodes |
| `janitor` verb (`--retention-days`, `--direct-state-history-versions`, `--keep-in-use`) | `janitor` | `run.janitor` on every node of the target |
| `--max-microbatches`, `--no-load`, `--no-tests`, `--no-audits`, `--no-python`, `--fail-fast`, `--selection-diagnostics`, `--verbose` | `build` | `run.adhoc` |
| `--concurrency`, `--test-timeout`, `--case`, `--inspect`, `--state`, `--fail-on-error`, `--fail-on-stale` | Matching verbs | `run.adhoc` |
| `priority > 0` | All | `run.prioritise` |

Flags that read another target (`--defer-*`), drop safety checks (`--allow-missing-migration-origin`,
`--no-sql-analysis`, `--no-cache`), drop views early (`--drop-old-name-view`), print SQL (`--debug`),
read local files/Git (`--since`, `--explain`, `--select-file`), or override target/project/output
flags (`--target`, `--to`, `--as`, `--project-dir`, `--dbt-*`, `--json`, `--manifest`) are refused.
