<!-- generated-by: sqlbuild skills -->

# Orchestration

> Declare jobs, job groups, schedules, calendars and sensors, and run them with the SQLBuild server and Web UI.

Online: https://sqlbuild.com/docs/concepts/orchestration/

SQLBuild's orchestrator schedules, runs, and monitors your project without an external workflow
engine. Declare jobs and job groups in TOML and calendars and sensors in Python; `sqb compile`
validates them, a code location publishes them, and the server and Web UI run and track them.

```toml
# orchestration/jobs/nightly_orders_job.toml
name = "nightly_orders_job"
description = "Orders and their daily totals"
select = "+order_totals"
schedule = { cron = "0 2 * * *", timezone = "UTC" }
```

Run any job locally on the command line or launch the full server and UI locally with `sqb dev`:

```bash
sqb build nightly_orders_job
sqb dev
```

## Project layout

| Folder | Holds | Required name suffix |
| --- | --- | --- |
| `orchestration/jobs/` | One job per `.toml` file | `_job` |
| `orchestration/job_groups/` | One job group per `.toml` file | `_job_group` |
| `orchestration/calendars/` | One calendar per `.py` module | `_calendar` |
| `orchestration/sensors/` | One sensor per `.py` module | `_sensor` |

- Subfolders are allowed (for example `orchestration/jobs/finance/revenue_job.toml`).
- Names must end with their folder's suffix and are unique across the whole project.
- Python files or folders starting with `_` under `calendars/` or `sensors/` (such as
  `sensors/inventory/_helpers/`) are private support modules and may not declare calendars or
  sensors.
- Any other file or folder under `orchestration/` fails compilation with `D017`.
- All job and sensor selectors are validated at `sqb compile` time.

## Guides

    Build, clone, and janitor jobs, per-job settings, overlap, retries, and worker resources.
    Run dependent jobs together, configure failure handling, and pin snapshot versions.
    Cron schedules and Python calendars for dynamic run times.
    React to runs, nodes, checks, source freshness, platform events, or external polls.
    Control parallelism with concurrency, max_workers, write claims, overlap, and pools.
    Monitor health, plan builds, run ad-hoc commands and reruns, and sync warehouse history.
    Configure authentication, project roles, webhooks, retention, run output, and upgrades.
