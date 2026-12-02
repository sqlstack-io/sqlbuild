<!-- generated-by: sqlbuild skills -->

# Recall

> The local history of every command: what ran, what it executed, and what it printed.

Online: https://sqlbuild.com/docs/concepts/observability/recall/

## Contents

- An investigation, start to finish
- What is recorded
- How a run ended
- Selection
- Audit evidence
- Git revision
- Where a run came from
- Settings
- Output limit
- Server runs
- Retention
- When the store cannot be written
- Sharing history in ClickHouse
- Filtering what Recall stores
- Querying history
- Relationship to compute logs

Recall records each `sqb` invocation in a local SQLite store, or in a shared
[ClickHouse store](recall-clickhouse.md), so you can ask what happened after the fact: which command ran, how it ended, which statements it executed and how long they took, and
exactly what it printed. Recall is on by default and needs no setup.

## An investigation, start to finish

The waffle shop example's `daily_revenue` model has an audit, `revenue_is_non_negative`, at warn
severity. One night the payments feed starts recording a refund as a negative payment. The unit tests
still pass, because they run on mocked data. The build finishes with a warning that nobody reads.

The next morning, ask when the audit started failing, and what each of those builds reported:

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

The audit started warning on the latest build, and that build still exited 0, so nothing alerted.

See the rows the audit flagged, which Recall keeps as the audit's evidence:

```bash
sqb recall query \
  "SELECT r.text FROM audit_results a JOIN artifacts r
     ON r.invocation_id = a.invocation_id AND r.digest = 'sha256:' || a.sample_digest
   WHERE a.audit_name = 'revenue_is_non_negative' AND a.outcome <> 'pass'
   ORDER BY a.invocation_started_at DESC LIMIT 1"
```

See what that build printed, exactly as the scheduler saw it:

```bash
sqb recall output last --tail 5
```

```
  daily_revenue
    audit revenue_is_non_negative returned 1 row

Checks  PASS=81  WARN=1  FAIL=0  INSUFFICIENT=0  TOTAL=82
✓ Completed with warnings  PASS=17  WARN=0  FAIL=0  SKIP=0  TOTAL=17  (3.08s)
```

Then check what is true in the warehouse now, with `sqb recall query` again:

```bash
sqb recall query --backend warehouse \
  "SELECT payment_id, order_id, amount_cents, paid_at FROM prod.stg_payments WHERE amount_cents < 0"
```

```
┌────────────┬──────────┬──────────────┬─────────────────────┐
│ payment_id │ order_id │ amount_cents │       paid_at       │
│  INTEGER   │ INTEGER  │   INTEGER    │      TIMESTAMP      │
├────────────┼──────────┼──────────────┼─────────────────────┤
│          9 │        8 │        -2200 │ 2026-04-03 15:42:00 │
└────────────┴──────────┴──────────────┴─────────────────────┘

1 row
```

Payment 9 is a refund recorded as a negative payment, and it is still in prod. A coding agent can
follow the same steps: the history is SQL over the [views](#querying-history), and every query can
return `--json`.

## What is recorded

For every recorded invocation, Recall keeps:

- the invocation itself: command, arguments, target, adapter, status, exit code, and timing, and
  for a failed invocation its cause as `error_type`, `error_code` and a one-line
  `error_message`, also when the command reported the failure only through its exit code (for
  example `sqb debug` failing to connect records `ConnectionError` and `C980`);
- the selectors it ran with, see [Selection](#selection);
- whether it finished attributing warehouse cost, as `cost_status`: `complete`, `partial`,
  `pending`, `unavailable` or `collection_failed`, or `NULL` for an adapter without cost
  attribution;
- the commit it ran from (`git_revision`), see [Git revision](#git-revision);
- where it came from (`origin`) and, for an orchestrated run, the job and run that started it, see
  [Where a run came from](#where-a-run-came-from);
- its [lifecycle events](../observability.md): runs, resource attempts, statements,
  retries, and audit results;
- the SQL text of every executed statement, including statements that failed or were cancelled,
  stored once per distinct statement and shared across invocations;
- the rows a failing audit flagged, see [Audit evidence](#audit-evidence);
- its stdout and stderr, byte for byte, in the order they were written, up to
  [`max_output_bytes`](#output-limit) of each stream;
- framework diagnostics at or above `diagnostics_min_severity`.

Writes happen on a background thread and never fail the command. A command that cannot record all
of its history still succeeds, prints a warning followed by its own final status, and
`output_invocations` reports the gap.

`sqb recall` only reads history: it publishes no lifecycle events, runs no project sinks, and keeps
no compute logs, so a query starts quickly. Every command is recorded except `sqb recall` itself, commands that create a project (such as
`sqb init`), and raw-query `sqb diff`. Commands `sqb` answers without starting Python are not
recorded either: a `sqb compile` answered from the launcher's warm cache, and `sqb clean`, `sqb skills`,
`sqb rules list` and `sqb rules show` in a project with no custom rules, rule options or sinks.

The store is `logs/recall.sqlite3` in the project directory. Add `logs/` to `.gitignore`; the store
can contain sensitive SQL, output and audit evidence.

## How a run ended

`invocations.status` is one of:

| Status | Meaning |
|--------|---------|
| `completed` | The command exited 0 |
| `failed` | The command exited with an error |
| `cancelled` | The command was stopped by SIGTERM or Ctrl-C; `signal_number` is `15` or `2` |
| `running` | The command is still running: its heartbeats are recent |
| `abandoned` | Its heartbeats stopped without an end: the process died, for example after SIGKILL or running out of memory |
| `unknown` | Recall has neither an end nor a heartbeat for it |

Ctrl-C stops a command at any point, also at a prompt such as a warehouse sign-in: it cancels the
statements it is running, cleans up, prints `error: interrupted (Ctrl+C)` and exits with code 130.
When nothing can unwind it, such as a driver that asks again or reads on another thread, it is
ended after 0.6 seconds if it has run no statement or is still opening the connection it was
waiting for. While [discovered steps](../python-nodes/discovered-nodes.md) run, their
own cancel ends it instead, within 5 seconds. Otherwise press Ctrl-C again to end it. A command ended that way can't record its
end, so Recall shows it `abandoned`.

A command stopped by SIGTERM, as an orchestrator stops a job, ends the way Ctrl-C ends it: it
cancels the statements it is running, records its real end time, its output and exit code 143,
prints `error: terminated by SIGTERM`, and exits with code 143. It does this also when it was
started with SIGINT ignored, as a script starts a background job and some process managers start a
service; SIGINT and Ctrl-C then stay ignored. A second SIGTERM ends the process at once. Recall
keeps heartbeating while the command discovers and compiles the project, so a run stopped in any
phase is never mistaken for one that died. An `abandoned` run cannot record its end:
its `ended_at` is its last heartbeat and `ended_at_estimated` is `1`.

## Selection

`invocations.selection` is the JSON array of selectors the command ran with: positional selectors,
`--select`, and the selectors read from each `--select-file`, whose paths are in `selector_files`.
`selection_count` counts them. At most 64 KiB of selectors are kept; beyond that the list is cut
and `selection_truncated` is `1`, while `selection_count` still counts all of them.

## Audit evidence

When an audit warns or fails, Recall keeps its [evidence](../audits.md#evidence): up to
`evidence_limit` of the rows it flagged. `audit_results` counts them in `evidence_count`, sets
`evidence_truncated` to `1` when the limit cut rows off, and names the stored rows by
`sample_digest`. Read them from `artifacts`, joined on that digest:

```sql
SELECT r.text FROM audit_results a JOIN artifacts r
  ON r.invocation_id = a.invocation_id AND r.digest = 'sha256:' || a.sample_digest
WHERE a.outcome <> 'pass'
```

The evidence holds data values from your warehouse. Choose which failures keep it with
`audit_evidence`:

| Value | Keeps evidence for |
|-------|--------------------|
| `warn-and-error` (default) | Audits that warn or fail |
| `error` | Audits that fail at error severity |
| `off` | No audit |

`evidence_count` always counts the rows the audit kept as evidence; `sample_digest` is `NULL` when
Recall did not store them.

## Git revision

`invocations.git_revision` is the commit `HEAD` names in the repository above the project
directory, including git worktrees and submodules, whose `.git` is a file pointing at the
repository. Deployments usually have no `.git` at all, so set the revision when building the image
or starting the job, or comparing production runs by `git_revision` finds nothing:

```bash
export SQLBUILD_GIT_REVISION="$(git rev-parse HEAD)"   # recorded as git_revision
export SQLBUILD_GIT_DIRTY=false                        # optional: recorded as git_dirty (true/false)
```

`SQLBUILD_GIT_REVISION` takes precedence over the repository. Without `SQLBUILD_GIT_DIRTY`,
`git_dirty` is `NULL`.

## Where a run came from

Every command is recorded in the store of the target it ran against, including a quick
`sqb debug --target prod --no-connection` on a laptop. Each invocation therefore says where it came
from, so a local check reads differently from a failed scheduled build:

- `origin` is `orchestrated` when a SQLBuild server launched the command on a location,
  `integration` when another integration such as Dagster started it (both record
  `external_context`), `ci` when the command ran in CI, and `local` otherwise. CI is detected from
  the variables CI systems set: `CI`, `GITHUB_ACTIONS`, `GITLAB_CI`, `BUILDKITE`, `JENKINS_URL`,
  `CIRCLECI`, `TF_BUILD`, `TEAMCITY_VERSION`, `BITBUCKET_BUILD_NUMBER` and `CODEBUILD_BUILD_ID`
  (any value other than empty, `false` or `0`).
- `command_mode` says what a diagnostic command checked: `sqb debug` records `config_only` with
  `--no-connection` and `config_and_connection` otherwise. Recall never stores a command's raw
  arguments, which can hold secrets.
- `external_context` is the JSON object the integration supplied. The `invocations` view exposes
  its common fields as columns: `integration` (for example `dagster`), `integration_job`,
  `integration_run_id` and `integration_retry`. The Dagster integration also records `step_key`
  and `partition_key`, and a SQLBuild server records `group_name` for a job that ran in a group;
  read these from `external_context` with the store's JSON functions.

## Settings

Configure Recall in `[recall]` in `sqlbuild_project.toml`. A `[targets.<name>.recall]` table
overrides individual keys for one target.

```toml
[recall]
retention = "30d"             # days of history to keep; also accepts hours, such as "720h"
shutdown_timeout = "3s"       # longest delay Recall may add when a command exits
diagnostics_min_severity = "info"
max_output_bytes = 2097152    # bytes of each output stream to keep; 0 keeps everything
audit_evidence = "warn-and-error"

[targets.ci.recall]
enabled = false               # do not record runs against the ci target
```

| Key | Default | Description |
|-----|---------|-------------|
| `enabled` | `true` | Set to `false` to stop recording |
| `write_connection` | (none) | The connection every command writes its history to: a `sqlite` connection whose `path` names the store, or a `clickhouse` connection. Requires `read_connection` in the merged settings: `[recall]`, the target's table or `sqlbuild_local.toml` may set either. Defaults to `logs/recall.sqlite3` |
| `read_connection` | (none) | The connection `sqb recall query`, `schema` and `output` read; may name the same connection as `write_connection`. Set alone to read shared history while this machine's own commands record to `logs/recall.sqlite3` |
| `retention` | `"30d"` | How long invocations are kept, in days (`d`) or hours (`h`), up to 3650 days |
| `shutdown_timeout` | `"3s"` | The cap on time spent flushing history at exit, in `s` or `ms`, up to 10 minutes |
| `diagnostics_min_severity` | `"info"` | `trace`, `debug`, `info`, `warning`, `error`, or `critical` |
| `max_output_bytes` | `2097152` for the local store | Bytes of stdout and of stderr kept per invocation, an integer; `0` keeps everything. See [Output limit](#output-limit) |
| `audit_evidence` | `"warn-and-error"` | Which failing audits keep the rows they flagged: `warn-and-error`, `error`, or `off`. See [Audit evidence](#audit-evidence) |

To turn Recall off for the whole project:

```toml
[recall]
enabled = false
```

Recall never delays the start of a command. At exit it waits at most `shutdown_timeout` for queued
history to reach the store; anything left is counted as dropped. A second Ctrl-C stops waiting at
once.

## Output limit

Recall keeps at most `max_output_bytes` of each output stream per invocation: the first half and
the last half, byte for byte. The local SQLite store defaults to 2 MiB, so a command that prints
more keeps its first and last MiB of stdout and of stderr. Set `max_output_bytes = 0` to keep
everything, or a larger number to keep more; a `[targets.<name>.recall]` table can set it for one
target. The command itself prints nothing about the limit.

The middle that was left out is one gap: `output_invocations` reports `gap_reason = 'truncated'`,
the left-out byte count in `truncated_bytes`, and `complete = 0`. `sqb recall output` prints a
note in its place:

```
… 23.6 MB of stdout not recorded (kept the first and last 1 MiB). Raise [recall] max_output_bytes to keep more.
```

The end of a stream is held in memory until the command exits, so a process that is killed keeps
only the first half.

## Server runs

Runs the server starts on a location land in that target's Recall store too, so
`sqb recall query --target prod` shows a scheduled build beside local and CI runs. The location
copies each run into the store once the run finishes.

```bash
sqb recall query --target prod \
  "SELECT invocation_started_at, command, origin, status FROM invocations
   ORDER BY invocation_started_at DESC LIMIT 5"
```

- The location running `sqb location serve` copies finished runs about every five minutes, through
  the target's `write_connection`. That connection reads the store to find what it lacks, so a
  ClickHouse writer needs `SELECT` as well as `INSERT`.
- Only runs the store still needs within `retention` are copied, and each lands once, however
  often a copy is retried.
- While the store can't be written, the location keeps trying. **Problems** shows the target once
  its oldest waiting run has waited for an hour, or once no copy pass has succeeded for an hour,
  with how many runs wait and the newest error, until a pass succeeds.
- The server keeps a finished run's log for its `run_log_days`, 14 days by default
  ([server retention](../orchestration/server.md#set-retention)). A run not copied by then isn't copied.
- A target with Recall disabled copies nothing.

## Retention

Commands occasionally prune invocations older than `retention`, with all of their events, output,
and diagnostics. SQL text is removed once no remaining invocation references it. Pruning runs in
the background within the exit budget and never removes an invocation that is still running.

## When the store cannot be written

If the store location is not writable, the command still runs and prints a notice on stderr with
the SQL an administrator can use to create the store; the notice comes before the command's own
output whenever the problem is visible from file permissions. The notice
repeats at most once a day. If the store file is not a SQLite database, Recall moves it aside to
`recall.sqlite3.corrupt-<UTC timestamp>`, starts a fresh store, and says so once. Commands that
find the same corrupt file coordinate through `recall.sqlite3.lock`, so only one of them moves it.

A `write_connection` on any adapter other than `sqlite` or `clickhouse` is not supported; Recall
prints a notice and records nothing.

## Sharing history in ClickHouse

Recall writes to a local SQLite store by default. To keep one history for a team, CI and production
runs, point it at ClickHouse; see
[Sharing Recall in ClickHouse](recall-clickhouse.md).

## Filtering what Recall stores

By default Recall stores every lifecycle event and every output byte. To decide yourself, write a
[sink](event-sinks.md) with a parameter annotated `RecallWriter`: it replaces
Recall's default for its stream, and Recall stores only what it publishes.

```python
from sqlbuild.recall import RecallWriter
from sqlbuild.event_sinks import CommandOutputRecord, command_output_event_sink

@command_output_event_sink
def recall_output(record: CommandOutputRecord, writer: RecallWriter) -> None:
    redacted: bytes = record.data.replace(b"secret-token", b"[redacted]")
    writer.publish_command_output(record.replace(data=redacted))
```

- A `@command_output_event_sink` replacement receives each output chunk with its exact bytes in
  `record.data` (record schema version 2). `record.replace(data=…, message=…)` returns a copy that
  keeps the record ID and sequence; publish at most one record per call.
- A `@lifecycle_event_sink` replacement receives each event its `event_kinds` and `min_severity`
  accept and keeps it with `writer.publish_lifecycle(event)`.
- Both replacements run on Recall's background thread, so a slow one never delays the command or
  other sinks by more than `shutdown_timeout`; what it has not handled by then is counted as
  `dropped`. Output written before discovery finishes is held until the replacement can see it.
- A record the sink does not publish is counted as `filtered`; a sink that raises an exception has
  its record counted as `failed`, and Recall never falls back to storing the unfiltered record. The
  command's exit code and output are unaffected. `output_invocations.filter_active` is `1` for invocations
  that ran a replacement.
- There is at most one replacement per stream; discovery fails with `D015` naming each
  `path:function` otherwise. A replacement takes only its record and the writer, not providers, and
  the provider name `recall_writer` is reserved.
- Other sinks keep receiving every record. With `enabled = false`, no replacement runs.

## Querying history

Use [`sqb recall`](../../cli/recall.md) to read the store: `sqb recall query` for questions and
`sqb recall output` for what a command printed. The views fold the raw `recall_*` tables for you
(duplicate deliveries, terminal facts, retention), so start there; query the store's database
directly only for something the views do not expose. Queries are read-only `SELECT` statements,
in the store's SQL dialect, against these views:

| View | One row per |
|------|-------------|
| `invocations` | Invocation, with status, exit code, and timing |
| `statements` | Executed statement, with resource, kind, purpose, outcome, duration, and row counts |
| `audit_results` | Evaluated audit, with its evidence count |
| `events` | Lifecycle event |
| `diagnostics` | Retained diagnostic |
| `artifacts` | Captured SQL or audit evidence an invocation used, with its text; join on `digest` |
| `output_invocations` | Invocation's output, with completeness |
| `output_transcripts` | Invocation's stdout, stderr, and combined output |
| `output_tail` | Recent output chunk |
| `conflicts` | Record written twice with different content |

Output shows an invocation ID by its first eight characters, such as `38ecc95e`. Any unique prefix
names the invocation: `sqb recall output 38ecc95e` works, and a prefix that matches more than one
invocation fails and lists the matches. In SQL, match a prefix with
`invocation_id LIKE '38ecc95e%'` on SQLite or `startsWith(invocation_id, '38ecc95e')` on ClickHouse.

Run `sqb recall schema` for every column, and check the values a column holds before filtering on
it, for example `SELECT DISTINCT resource_kind, purpose FROM statements`: a model's
`resource_kind` is its materialization, such as `table` or `view`, and its build statements have
`purpose = 'model_build'`. On Snowflake, the statements that read query history for cost
attribution have `purpose = 'cost_telemetry'`.

`statements.outcome` is `completed`, `failed`, `handled` or `no_terminal`. A `handled` statement
failed, and SQLBuild recovered from it: for example, a cost history read that timed out and was
read again in smaller windows. `no_terminal` means the statement never reported an end, usually
because the process died. `sql_available` is `1` when the statement's SQL is in `artifacts`; when it
is `0`, `sql_unavailable_reason` says why: `not_captured` when Recall never received the SQL, or
`expired_or_not_captured` when the statement references SQL text that is no longer stored, because
[retention](#retention) removed it or it was dropped before it was written.

A statement that ends shortly after it starts is one row in `events`: its `statement_completed` or
`statement_failed` row holds the start time in `started_at`, and it has no `statement_started` row.
A statement that is still running, or ran longer, keeps its `statement_started` row.
`statements.started_at` reads both, so take statement timings from `statements` rather than pairing
rows in `events`.

Every view has `invocation_id` and `invocation_started_at`. Filter on them to keep a query cheap:
on a ClickHouse store, a filter on either reaches the table reads, so a query about one invocation or
the last day reads that part of the store instead of folding the whole retention window.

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

`statements.query_id` is the warehouse's own ID for the statement on Snowflake (the query ID) and
ClickHouse (the `query_id` in `system.query_log`). Look it up in the warehouse's query history to
see what Recall does not record, such as the warehouse size, queueing and spilling behind a slow
statement. It is `NULL` on DuckDB and BigQuery; a BigQuery statement's job ID is in its
`statement_submitted` event instead, as `payload` field `job_id` in `events`.

## Relationship to compute logs

Compute logs (`logs/<date>/<invocation_id>/stdout.log`, `stderr.log`, and `diagnostics.jsonl`) are
written alongside Recall. Recall stores the same output bytes, captured at the same point, so
`sqb recall output` matches the compute log files.
