<!-- generated-by: sqlbuild skills -->

# Recall

> The local history of every command: what ran, what it executed, and what it printed.

Online: https://sqlbuild.com/docs/concepts/observability/recall/

## Contents

- An investigation, start to finish
- What is recorded
- How a run ended
- Audit evidence
- Git revision
- Where a run came from
- Settings
- Output limit
- Server runs
- Retention
- Filtering what Recall stores
- Querying history

Recall records each `sqb` invocation in a local SQLite store (`logs/recall.sqlite3`), or in a
shared [ClickHouse store](recall-clickhouse.md), so you can inspect what
ran, how it ended, which SQL statements executed, which audits flagged rows, and what was printed.
Recall is enabled by default with no setup.

A SQLBuild server also keeps Recall's tables in its own control database (SQLite, or PostgreSQL
when deployed) for the runs its locations execute, and copies them to each target's Recall store
(see [Server runs](#server-runs)).

## An investigation, start to finish

Suppose `daily_revenue` has a warning-level audit `revenue_is_non_negative`. A negative refund
lands in production, unit tests still pass on mocked data, and the scheduled build exits `0` with a
warning.

Check when the audit started warning:

```bash
sqb recall query \
  "SELECT a.invocation_started_at AS run, a.outcome, a.violation_count, i.status, i.exit_code
   FROM audit_results a JOIN invocations i USING (invocation_id)
   WHERE a.audit_name = 'revenue_is_non_negative' ORDER BY run DESC LIMIT 3"
```

```
┌─────────────────────────────┬─────────┬─────────────────┬───────────┬───────────┐
│             run             │ outcome │ violation_count │  status   │ exit_code │
│            text             │  text   │     integer     │   text    │  integer  │
├─────────────────────────────┼─────────┼─────────────────┼───────────┼───────────┤
│ 2026-10-20T00:01:44.784683Z │ warn    │               1 │ completed │         0 │
│ 2026-10-20T00:00:34.652468Z │ pass    │               0 │ completed │         0 │
│ 2026-10-19T23:59:23.827831Z │ pass    │               0 │ completed │         0 │
└─────────────────────────────┴─────────┴─────────────────┴───────────┴───────────┘

3 rows
```

Inspect the flagged rows captured as audit evidence:

```bash
sqb recall query \
  "SELECT r.text FROM audit_results a JOIN artifacts r
     ON r.invocation_id = a.invocation_id AND r.digest = 'sha256:' || a.sample_digest
   WHERE a.audit_name = 'revenue_is_non_negative' AND a.outcome <> 'pass'
   ORDER BY a.invocation_started_at DESC LIMIT 1"
```

Read what that build printed:

```bash
sqb recall output last --tail 5
```

```text
  daily_revenue
    audit revenue_is_non_negative returned 1 row

Checks  PASS=81  WARN=1  FAIL=0  INSUFFICIENT=0  TOTAL=82
✓ Completed with warnings  PASS=17  WARN=0  FAIL=0  SKIP=0  TOTAL=17  (3.08s)
```

Verify the current state in the warehouse:

```bash
sqb recall query --backend warehouse \
  "SELECT payment_id, order_id, amount_cents, paid_at FROM prod.stg_payments WHERE amount_cents < 0"
```

Every `sqb recall` query accepts `--json`, so coding agents can follow the same workflow.

## What is recorded

For each recorded invocation, Recall captures:

- **Invocation metadata:** command, target, adapter, status, exit code, timing, error summary
  (`error_type`, `error_code`, `error_message`), cost attribution status (`cost_status`),
  selectors (`selection`, `selector_files`, `selection_count`, capped at 64 KiB with
  `selection_truncated`), and [origin](#where-a-run-came-from) / [Git revision](#git-revision).
- **Lifecycle and SQL:** [lifecycle events](../observability.md), every executed SQL
  statement (deduplicated in `artifacts`), and audit outcomes with
  [audit evidence](#audit-evidence).
- **Output and diagnostics:** stdout and stderr byte-for-byte up to
  [`max_output_bytes`](#output-limit), plus framework diagnostics at or above
  `diagnostics_min_severity`. Compute logs under `logs/<date>/<invocation_id>/` store the same
  output streams locally.

Recall writes asynchronously and never fails a command. If recording fails or drops data, the
command prints a warning to stderr and still exits with its own status.

`sqb recall` itself, project-creation commands (`sqb init`), raw-query `sqb diff`, and instant
local metadata/cache-hit commands are not recorded.

Add `logs/` to `.gitignore`: `logs/recall.sqlite3` can contain SQL, output, and warehouse rows from
audit evidence.

## How a run ended

`invocations.status` records one of:

| Status | Meaning |
| --- | --- |
| `completed` | Exited `0` |
| `failed` | Exited with an error |
| `cancelled` | Stopped by SIGTERM (`signal_number = 15`, exit `143`) or Ctrl-C (`signal_number = 2`, exit `130`) |
| `running` | Still active (recent heartbeat) |
| `abandoned` | Heartbeats stopped without a terminal event (for example SIGKILL or OOM); `ended_at` is the last heartbeat (`ended_at_estimated = 1`) |
| `unknown` | Neither a terminal event nor a heartbeat was recorded |

On Ctrl-C or SIGTERM, SQLBuild cancels running statements, records the end state, and exits `130`
or `143`. Pressing Ctrl-C or sending SIGTERM a second time exits immediately, which may leave the
run `abandoned`.

## Audit evidence

When an audit warns or fails, Recall stores up to `evidence_limit` of the flagged rows
([audit evidence](../audits.md#evidence)) in `artifacts` keyed by `sample_digest`:

```sql
SELECT r.text FROM audit_results a JOIN artifacts r
  ON r.invocation_id = a.invocation_id AND r.digest = 'sha256:' || a.sample_digest
WHERE a.outcome <> 'pass'
```

Because evidence contains warehouse values, control what is stored with `audit_evidence`:

| Value | Keeps evidence for |
| --- | --- |
| `warn-and-error` (default) | Audits that warn or fail |
| `error` | Audits that fail at error severity only |
| `off` | No audits (`sample_digest` is `NULL`) |

## Git revision

Recall reads `HEAD` from the enclosing Git repository (including worktrees and submodules). In
deployments without `.git`, pass the commit via environment variables so production runs remain
comparable:

```bash
export SQLBUILD_GIT_REVISION="$(git rev-parse HEAD)"   # recorded as git_revision
export SQLBUILD_GIT_DIRTY=false                        # optional: recorded as git_dirty
```

`SQLBUILD_GIT_REVISION` takes precedence over `.git`.

## Where a run came from

Because every command targeting a warehouse writes to that target's Recall store, invocations
record where they came from so local checks stay distinct from scheduled production builds:

- **`origin`:** `orchestrated` (SQLBuild server), `integration` (such as Dagster), `ci` (detected
  from standard CI environment variables), or `local`.
- **`command`:** A SQLBuild server run records the command it ran, such as `build` or `clone`,
  with no `subcommand`. Its `invocation_id` starts with `worker/`. Rows with command `location`
  are server runs too; `origin = 'orchestrated'` finds every server run.
- **`command_mode`:** For diagnostic commands such as `sqb debug`, distinguishes `config_only`
  (`--no-connection`) from `config_and_connection` without storing raw CLI arguments that could
  carry secrets.
- **`external_context`:** Integration metadata JSON. The `invocations` view exposes `integration`,
  `integration_job`, `integration_run_id`, `integration_group_run_id`, and `integration_retry`;
  additional fields (such as Dagster `step_key`/`partition_key` or server `group_name`) are
  queryable via JSON functions. For a SQLBuild server job:
  - `integration_group_run_id` is the group run the job ran in; empty outside a group.
  - `integration_retry` is the number of the automatic retry it ran as, starting at 1. A member's
    first try in a group run that was retried automatically carries the group's retry number. It
    is empty for a first try and for a retry a person asked for. Dagster records `0` for a first
    try.

## Settings

Configure Recall under `[recall]` in `sqlbuild_project.toml`, or override per target under
`[targets.<name>.recall]`:

```toml
[recall]
retention = "30d"
shutdown_timeout = "3s"
diagnostics_min_severity = "info"
max_output_bytes = 2097152
audit_evidence = "warn-and-error"

[targets.ci.recall]
enabled = false
```

| Key | Default | Description |
| --- | --- | --- |
| `enabled` | `true` | Set `false` to disable recording |
| `write_connection` | (none) | `sqlite` or `clickhouse` connection for writing history (requires `read_connection`). Defaults to `logs/recall.sqlite3` |
| `read_connection` | (none) | Connection read by `sqb recall query`, `schema`, and `output`. Set alone to read shared history while recording locally |
| `retention` | `"30d"` | History retention in days (`d`) or hours (`h`), up to `3650d` |
| `shutdown_timeout` | `"3s"` | Max exit flush wait (`s` or `ms`, up to `10m`) |
| `diagnostics_min_severity` | `"info"` | `trace`, `debug`, `info`, `warning`, `error`, or `critical` |
| `max_output_bytes` | `2097152` | Max bytes kept per stream (stdout/stderr); `0` keeps all |
| `audit_evidence` | `"warn-and-error"` | `warn-and-error`, `error`, or `off` |
| `record_settings` | `true` | Record each command's run settings, including `--vars` values, which a later [`failed:<id>`](../selectors.md#starting-from-the-runs-settings) command starts from; `false` records none |

## Output limit

Recall keeps up to `max_output_bytes` of each stream (default 2 MiB locally: the first half and
last half). Omitted middle bytes are recorded as a single gap (`gap_reason = 'truncated'`,
`truncated_bytes`, `complete = 0` in `output_invocations`), and `sqb recall output` prints a marker
showing how many bytes were skipped. Set `max_output_bytes = 0` to keep complete output. A process
that is forcefully killed keeps only the first half.

## Server runs

Runs executed by a SQLBuild server location are copied into that target's Recall store so
`sqb recall query --target prod` shows scheduled runs alongside local and CI runs.

The server first records each run in the Recall tables of its control database. `sqb location-worker serve`
copies finished runs from there every 5 minutes through the target's `write_connection`. To copy on
another interval, set `SQLBUILD_RECALL_DELIVERY_SECONDS` from 1 to 600; `sqb location-worker serve` refuses
to start with a longer interval, because passes further apart skip runs.
The writer needs `SELECT` and `INSERT` on the store: it reads which runs the store already holds
before it writes the rest. Copies are idempotent and only cover runs within `retention`.

When the `write_connection` is a ClickHouse connection that the run process's own environment resolves,
the run process also writes its history there while the run is running, so a running run shows in
`sqb recall query` before it ends. The store holds an invocation once it has both the
invocation's `recall_invocations` row and its `recall_delivery` rows. A run process that writes its
history in full writes them when it exits, and the copy skips that invocation. If the store
refuses one of the run process's writes, a write to the server has to be retried, or the run process is too
close to its shutdown deadline, the run process stops writing there and the copy writes the whole
invocation again. The Recall views show each row once;
the raw `recall_*` tables can hold a second copy until ClickHouse merges them.

A run process stopped before it recorded its invocation leaves events but no `recall_invocations` row.
Once its run has ended and no more of its rows can come, the copy writes that row with
`history_incomplete` set. The row names the command and subcommand when the invocation recorded a
heartbeat, and leaves them empty otherwise.

A run process can lose its last events, including its ending, when it can't send them to the server
before its shutdown deadline. The copy then adds the ending from the run's final state, with
`producer = 'scheduler'`: `invocation_completed` when the run succeeded or warned, and
`invocation_failed` when it failed, was cancelled, or was a group member blocked by another. The
invocation reads `completed` or `failed` with its history incomplete. If the run process's own ending
reaches the store too, the invocation still reads the server's outcome. A run process the server killed
or lost gets no ending and reads `abandoned`. The ending is added while a run is copied, so an
invocation already in the store keeps what it was copied with.

A run process stopped before it exited leaves no `recall_delivery` rows. Once no more of its rows can
come, the copy writes one for each stream with `flush_complete = 0`, so `output_invocations` shows
the invocation's output as incomplete.

The server deletes a finished run's log
[`run_log_days`](../orchestration/server.md#set-retention) after it ends (14 days by
default), whether or not the store holds it. **Problems** in the UI warns before that happens and
counts what was lost:

| Problem | Shows when | [Platform webhook](../orchestration/server.md#receive-platform-events) event |
| --- | --- | --- |
| Recall copies waiting | A finished run has waited over an hour, or no copy has succeeded for an hour. Names the date the oldest waiting run is deleted, and the last error | No |
| Recall copies near deletion | The oldest waiting run is halfway to that date | Once per outage, as `recall_prune_soon`. Runs already waiting when it fired don't fire it again |
| Runs lost before Recall | The server deleted runs the store didn't hold. Counts them | Once per run, as `recall_run_lost` |

A missing grant shows as **Recall copies waiting** with the store's error, for example a refused
`SELECT`. Targets with Recall disabled copy nothing.

## Retention

Local SQLite stores periodically prune invocations older than `retention` along with their events,
output, diagnostics, and unreferenced SQL text. Running invocations are never pruned.

If the store is unwritable, the command still succeeds and prints a notice on stderr (with setup
SQL when applicable). A corrupt SQLite file is moved aside and replaced with a fresh store. Only
`sqlite` and `clickhouse` connections are supported for `write_connection`.

## Filtering what Recall stores

To filter or redact what Recall stores, write an
[event sink](event-sinks.md) that takes `RecallWriter`:

```python
from sqlbuild.recall import RecallWriter
from sqlbuild.event_sinks import CommandOutputRecord, command_output_event_sink

@command_output_event_sink
def recall_output(record: CommandOutputRecord, writer: RecallWriter) -> None:
    redacted: bytes = record.data.replace(b"secret-token", b"[redacted]")
    writer.publish_command_output(record.replace(data=redacted))
```

- A `@command_output_event_sink` replacement receives exact bytes in `record.data` and publishes at
  most one modified copy via `writer.publish_command_output(record.replace(...))`.
- A `@lifecycle_event_sink` replacement filters events matching its `event_kinds`/`min_severity`
  and keeps them via `writer.publish_lifecycle(event)`.
- At most one replacement is allowed per stream (`D015` on duplicates). Replacement sinks take only
  the record and `RecallWriter` (no providers; `recall_writer` is a reserved provider name).
- Records not published are counted as `filtered`; exceptions count as `failed` and never fall back
  to storing unfiltered data. Other sinks continue receiving every record.

## Querying history

Query the store with [`sqb recall query`](../../cli/recall.md) using read-only `SELECT` statements in
the store's SQL dialect. Always query the views (run `sqb recall schema` for full columns) rather
than raw `recall_*` tables:

| View | One row per |
| --- | --- |
| `invocations` | Invocation (status, exit code, timing, origin, error) |
| `statements` | Executed statement (resource, kind, purpose, outcome, duration, rows) |
| `audit_results` | Evaluated audit and its evidence count |
| `events` | Lifecycle event |
| `diagnostics` | Retained diagnostic |
| `artifacts` | Captured SQL or audit evidence (`digest`, `text`) |
| `output_invocations` | Output completeness and truncation summary |
| `output_transcripts` | Combined, stdout, and stderr transcripts |
| `output_tail` | Recent output chunk |
| `conflicts` | Record written twice with conflicting content |
| `server_requests` | API request of at least the server's `server_request_threshold_ms`, with where its time went and the snapshot and target it read; filled only in a server's control database (see [Find slow API requests](../orchestration/server.md#find-slow-api-requests)). Rows the database refuses, that arrive faster than it stores them, or that a stopping server hasn't stored within 10 seconds are dropped and logged as `server_requests_dropped records=<n> total=<n> reason=<why>`; recording never slows or fails a request |

`sqb recall output` accepts any unique invocation ID prefix (for example `38ecc95e`). In SQL,
filter by `invocation_id` or `invocation_started_at` to keep queries fast—especially on ClickHouse.

`statements.outcome` is `completed`, `failed`, `handled` (failed and recovered internally), or
`no_terminal` (process died mid-statement). When `sql_available = 0`, `sql_unavailable_reason` is
`not_captured` or `expired_or_not_captured`. Take statement timings from `statements` rather than
pairing `events` rows.

### Common questions

These run as written on the local SQLite store and on a ClickHouse store.

The latest runs of an orchestrated job, by the job name its integration records:

```bash
sqb recall query "SELECT invocation_id, invocation_started_at, status, duration_ms,
    integration_run_id, integration_retry
  FROM invocations WHERE integration_job = 'orders_job'
  ORDER BY invocation_started_at DESC LIMIT 5"
```

The latest scheduled and CI builds, leaving out local diagnostics such as `sqb debug`:

```bash
sqb recall query "SELECT invocation_id, invocation_started_at, command, origin, status
  FROM invocations
  WHERE command IN ('build', 'run', 'test', 'audit', 'seed')
    AND origin IN ('orchestrated', 'integration', 'ci')
  ORDER BY invocation_started_at DESC LIMIT 10"
```

The slowest models in a run:

```bash
sqb recall query "SELECT resource_name, resource_kind, sum(duration_ms) AS total_ms
  FROM statements WHERE invocation_id = '<invocation_id>' AND purpose = 'model_build'
  GROUP BY resource_name, resource_kind ORDER BY total_ms DESC LIMIT 10"
```

Audits that did not pass:

```bash
sqb recall query "SELECT invocation_started_at, audit_name, outcome, violation_count, execution_error
  FROM audit_results WHERE outcome <> 'pass'
  ORDER BY invocation_started_at DESC LIMIT 20"
```

What a run printed at the end:

```bash
sqb recall output <invocation_id> --tail 50
```

### From a statement to the warehouse

`statements.query_id` holds the warehouse query ID on Snowflake and ClickHouse
(`system.query_log`) so you can inspect warehouse queueing, sizing, and spilling. On BigQuery, look
up `job_id` in the `payload` of the `statement_submitted` row in `events`.
