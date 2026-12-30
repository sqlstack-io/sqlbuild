<!-- generated-by: sqlbuild skills -->

# Location health and sync

> Monitor location health verdicts, acknowledge attention items, sync warehouse history, and inspect published SQL.

Online: https://sqlbuild.com/docs/concepts/orchestration/health-and-sync/

## Contents

- Health and attention items
- Sync from the warehouse now
- Inspect published SQL

Monitor code-location health, acknowledge attention items, control how warehouse history syncs into
the [Web UI](../ui.md), and inspect a node's published SQL without a local checkout.

## Health and attention items

### Location health verdicts

The **Locations** page and each location's page show one verdict per target naming its worst open
problem:

- **Healthy** (green): no open problems.
- **Red (stops runs):** **Not checking in** (silent over 90s), **Work refused** (the server has
  refused the location's work requests for over a minute because it doesn't know that location
  process; clears at its next check-in), **Can't connect** (warehouse check failed), or **Deploy
  failed** (load failed with no earlier snapshot).
- **Amber (needs attention):** runs continue, but something needs action — for example **Running
  previous version**, **Sync failing**, **Sync stalled**, **Not tested**, an overdue schedule, a
  low calendar horizon, a failing sensor, or a lossy event sink.

Open problems also appear as a single banner line across every page except Overview and in the
server API (`/api/control/locations/{location_id}/targets/{target}/health` and
`/api/control/platform/problems`).

### Lost lifecycle events

Run processes and code locations count delivered, failed, and dropped events for project
[event sinks](../observability/event-sinks.md). A sink that loses events appears on the
target's attention list (for up to 7 days) until a subsequent run or report delivers all events.

### Acknowledge attention items

Anyone with access to a target's runs can acknowledge an item on the Overview's attention list to
hide it for everyone viewing the target (recorded in the security audit log):

- A problem run stays acknowledged until undone.
- An ongoing condition stays acknowledged until it worsens, clears (which automatically withdraws
  the acknowledgement), or exceeds `[server] attention_snooze` (default `"24h"`, `"0"` for no time
  limit).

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
| `[control] sync_retry_after` | `SQLBUILD_CONTROL_SYNC_RETRY_AFTER` | `"30s"` | Wait before retrying a failed warehouse read; repeated failures wait up to twice as long (min `"1s"`) |
| `[control] plan_slots` | `SQLBUILD_CONTROL_PLAN_SLOTS` | `4` | Plans the location runs at once, each in its own Python runtime (1 to 32), apart from the runtime that compiles, syncs, and checks sensors. A runtime planning a large project can use about 0.4–0.55 GB at its peak, so with 4 slots the location's 5 runtimes can take about 2.5 GB; lower it on a small host |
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
- A restarted location still skips state tables that haven't changed since its last sync, and a full
  re-read of a state table sends the server only the rows it doesn't already hold.
- Transient connection errors retry automatically without stopping the sync; 5 consecutive query or
  permission failures pause syncing until the next run, publish, or **Resume** click on Overview.
  The first retry waits `sync_retry_after` and later ones twice that, so with the default a paused
  sync has failed for about 3.5 minutes.
- A read with no reply within 2 minutes (longer for table statistics), or too large for the
  location's memory, retries with half the page after `sync_retry_after`. The sync stays running,
  with a **warehouse sync slow** warning in the location's log, until 5 reads in a row have failed
  this way (for table statistics, until a page of one relation fails); then it is flagged **Sync
  failing** while it keeps retrying smaller pages. The log has one line per page with its rows,
  size, and read time, for example `Warehouse history page: fingerprints, 2,000 rows, 1,840 KB in
  3.2 s`.
- When the control server is too busy to take a page or doesn't answer in time, the location sends
  the same page again after 5 seconds, doubling to a minute, with a **control server slow** warning
  in its log. The sync is flagged **Sync failing** only once this has gone on for 10 minutes without
  a page delivered, and its error names the last page the server took and when. A page the server
  didn't confirm is sent again, never skipped, so the history never has a gap.
- On Snowflake, a completed sync also resumes [dynamic models](../models/dynamic.md#when-a-build-dies)
  whose pausing build has been silent past `[dynamic] heartbeat_grace`.

## Inspect published SQL

Inspect a single node's raw and compiled SQL from the current publication without a local checkout
or warehouse connection (requires Developer, Admin, or a [project role](server-access.md#define-project-roles)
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
