<!-- generated-by: sqlbuild skills -->

# Plans, ad-hoc runs, and sync

> Monitor location health, acknowledge attention items, inspect published SQL, preview plans, run ad-hoc commands, and sync warehouse history.

Online: https://sqlbuild.com/docs/concepts/orchestration/ui/

## Contents

- Health and attention items
- Inspect published SQL
- Plan builds
- Run ad-hoc commands
- Sync from the warehouse now

Operational reference for the [SQLBuild Web UI](../ui.md) and control API: location health
verdicts, attention acknowledgements, published SQL inspection, offline plan previews, ad-hoc runs,
and warehouse history syncing.

## Health and attention items

### Location health verdicts

The **Locations** page and each location's page show one verdict per target naming its worst open
problem:

- **Healthy** (green): no open problems.
- **Red (stops runs):** **Not checking in** (silent over 90s), **Can't connect** (warehouse check
  failed), or **Deploy failed** (load failed with no earlier snapshot).
- **Amber (needs attention):** runs continue, but something needs action — for example **Running
  previous version**, **Sync failing**, **Sync stalled**, **Not tested**, an overdue schedule, a
  low calendar horizon, a failing sensor, or a lossy event sink.

Open problems also appear as a single banner line across every page except Overview and in the
server API (`/api/control/locations/{location_id}/targets/{target}/health` and
`/api/control/platform/problems`).

### Lost lifecycle events

Workers and code locations count delivered, failed, and dropped events for project
[event sinks](../observability/event-sinks.md). A sink that loses events appears on the
target's attention list (for up to 7 days) until a subsequent run or report delivers all events.

### Acknowledge attention items

Anyone with access to a target's runs can acknowledge an item on the Overview's attention list to
hide it for everyone viewing the target (recorded in the security audit log):

- A problem run stays acknowledged until undone.
- An ongoing condition stays acknowledged until it worsens, clears (which automatically withdraws
  the acknowledgement), or exceeds `[server] attention_snooze` (default `"24h"`, `"0"` for no time
  limit).

## Inspect published SQL

Inspect a single node's raw and compiled SQL from the current publication without a local checkout
or warehouse connection (requires Developer, Admin, or a [project role](server.md#define-project-roles)
with `view.sql`):

```bash
sqb control sql model:orders \
  --server https://control.example.com \
  --location-id "$LOCATION_ID" \
  --target development
```

The equivalent API endpoint is
`GET /api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/sql`. The node key must
be exact (no selectors). Every read is recorded in the security audit log without copying SQL text.

## Plan builds

Anyone with `view` on every node of a target can preview a `build` command on the Web UI's **Plan**
page (or via `POST /api/control/locations/{location_id}/targets/{target}/plans`).

Plans evaluate against the server's synced copy of warehouse metadata rather than connecting to the
warehouse, so previewing never wakes a suspended warehouse. Items that require a live warehouse check
(source freshness, retention, table types, column-rename support, unbuilt incremental cursors, or
unsynced external sources) are marked `unknown_until_run` and resolved when the actual build runs.

- Plans for commands naming a job include that job's `[settings]`.
- Identical requests reuse a cached plan for up to 10 minutes while the publication and synced copy
  are unchanged; click **Plan again** (or pass `"fresh": true`) for a fresh plan.
- Limits: `build` verb only, 1 waiting plan per person (4 per target), 10-minute expiry, 8 MiB max
  plan size.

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

- **`clone` and `janitor` dry runs** plan from the published version without reading the warehouse
  and return a `note` stating what is deferred until runtime (missing origin relations for `clone`;
  whole-target cleanup discovery for `janitor`).
- **Ad-hoc janitor floor:** `--retention-days` and `--direct-state-history-versions` can keep more
  than the project's [`[janitor]`](../../cli/janitor.md) settings (or defaults), never less. To clean
  up sooner, update the project and republish.

### Rerun past runs

A `build` whose selectors only reference past runs (`run:`, `failed:`, or `skipped:`) and stays
within their nodes requires only `run.rerun` (granted to Operator) instead of `run.adhoc`:

```json
{ "command": ["build", "--select", "failed:01a1e000-0000-7000-8000-000000000001+,run:01a1e000-0000-7000-8000-000000000001"] }
```

- In the Web UI, **Rerun** opens the Plan page prefilled with `failed:<id>+,run:<id>` (or
  `failed:<id>` if only audits failed).
- For a failed `clone`, retry failed items with
  `["clone", "--from", "production", "--select", "failed:<id>"]`. A `janitor` run's objects aren't
  project nodes, so rerun the whole janitor instead.
- You can target a run that is still executing; the server snapshots the currently failed or blocked
  nodes and queues the rerun until write claims release.
- Adding options such as `--full-refresh`, selecting nodes outside the named runs, targeting an
  ad-hoc, `clone`, or `janitor` run, or using a verb other than `build` requires `run.adhoc`.

### Permissions for flags and job settings

A `build` naming a job freezes and applies that job's `[settings]` (requiring `job.run`, plus
`run.rewrite_history` or `run.load` if the job's settings rewrite history or load sources; ad-hoc
runs never auto-retry).

| Flags | Verbs | Permission required |
| --- | --- | --- |
| `--select`, `-s`, `--exclude` | All | `run.adhoc` (or `run.rerun` for reruns) |
| `--full-refresh`, `--start-cursor*`, `--end-cursor*`, `--allow-*` | `build` | `run.rewrite_history` |
| `--warehouse` | All | `run.warehouse` (must be configured for the target on the location) |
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

## Sync from the warehouse now

A code location syncs build history, checks, and freshness from the warehouse on start, after each
server-started run, and on a timer (`sync_at_least_every`, default `30m`).

To trigger a sync automatically after local `sqb build` runs, configure `[control]` in
`sqlbuild_project.toml` and sign in with [`sqb login`](../../cli/login.md):

```toml
[control]
server = "https://control.example.com"
location = "orders-warehouse"
```

You can also click **Sync now** on the location's page or run `sqb control sync` (requires
Developer or Admin):

```bash
sqb control sync \
  --server https://control.example.com \
  --location-id "$LOCATION_ID" \
  --target development
```

| Setting | Environment variable | Default | Meaning |
| --- | --- | --- | --- |
| `[control] server` | `SQLBUILD_CONTROL_SERVER` | None | HTTPS server origin |
| `[control] location` | `SQLBUILD_CONTROL_LOCATION` | None | Location name notified by signed-in `sqb build` |
| `[control] sync_at_least_every` | `SQLBUILD_CONTROL_SYNC_AT_LEAST_EVERY` | `"30m"` | Max time between automatic syncs (`"0"` or `"off"` disables; min `"1m"`). Ignored on Databricks, ClickHouse, and MotherDuck |
| — | `SQLBUILD_CONTROL_CA_CERT` | None | Extra trusted PEM CA certificate |

### Warehouse cost of an always-on location

| Adapter | Reads needing running compute | Idle interval sync |
| --- | --- | --- |
| Snowflake | Only state tables changed since last sync; catalog, stats, and checks use cloud services | Every 30m (no warehouse resume if unchanged) |
| BigQuery | Every sync queries each state table (billed for bytes scanned) | Every 30m |
| Databricks | Every read runs on the SQL warehouse | Off |
| ClickHouse, MotherDuck | Every read wakes/uses compute | Off |
| PostgreSQL, SQL Server | Always-on (set `sync_at_least_every = "off"` for auto-pausing serverless) | Every 30m |
| DuckDB, SQLite | Local file only | Every 30m |

### Follow a sync

A location is ready to serve lineage, jobs, and code as soon as it compiles and publishes. Plan
previews, history, and costs show **Syncing warehouse history** until the first sync finishes.

- A running sync with no progress for 10 minutes is flagged **Sync stalled**.
- Transient connection errors retry automatically without stopping the sync; 5 consecutive query or
  permission failures pause syncing until the next run, publish, or **Resume** click on Overview.
- On Snowflake, a completed sync also resumes [dynamic models](../models/dynamic.md#when-a-build-dies)
  whose pausing build has been silent past `[dynamic] heartbeat_grace`.
