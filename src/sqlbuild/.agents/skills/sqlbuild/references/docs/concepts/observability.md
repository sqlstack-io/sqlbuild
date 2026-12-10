<!-- generated-by: sqlbuild skills -->

# Observability

> Find out what a run did, or send its events to your own systems.

Online: https://sqlbuild.com/docs/concepts/observability/

## Contents

- What SQLBuild records
- Lifecycle envelope
- Correlation and privacy
- Finding SQLBuild's statements in your warehouse
- Failure semantics

SQLBuild records what each command did, separately from what it prints. Use these records instead
of parsing terminal output.

| You want to | Use |
|-------------|-----|
| Find out what a past run did: what ran, its SQL, audit results, errors and output | [Recall](observability/recall.md) and [`sqb recall`](../cli/recall.md) |
| Send events or output to your own systems, such as a message queue or a monitoring tool | [Typed sinks](observability/event-sinks.md) |
| Store lifecycle events and query run state from your own Python application | [Execution history](observability/execution-history.md) |
| Read the result of the command you just ran | Its final `--json` output |

Recall is on by default and covers investigation for people and agents. Event sinks and execution history
are for building on SQLBuild's events elsewhere. The `stdout.log`, `stderr.log` and
`diagnostics.jsonl` files under `logs/<date>/` hold the same output as Recall; prefer
`sqb recall output`, which also works with a shared store.

## What SQLBuild records

| Record | What it holds | How far to rely on it |
|--------|---------------|-----------------------|
| `LifecycleEvent` | Each invocation, run, resource attempt, operation, statement, retry and audit | Complete once stored; events are never changed |
| `DiagnosticLog` | SQLBuild's structured diagnostics | Explanation only |
| [Recall](observability/recall.md) | Invocations, statements, SQL, audit results and output, locally or in ClickHouse | Best effort, for troubleshooting |
| `stdout.log` / `stderr.log` | The exact output of each process on this machine | For troubleshooting; Recall also stores it |
| `CommandOutputRecord` | Command output in bounded chunks, without colour codes, for remote systems | May be incomplete and may hold sensitive data |
| Final JSON output | The command's result | The result only, not what happened on the way |

## Lifecycle envelope

Events use lifecycle schema version 2:

```json
{
  "event_id": "9fb6d899754d4bd79c703067a8d5046c",
  "event_type": "statement_completed",
  "schema_version": 2,
  "producer": "sqlbuild",
  "producer_version": "0.91.0",
  "occurred_at": "2026-09-07T18:15:30.125000Z",
  "invocation_id": "4cc757dd93fe466aad2a220f1e76625e",
  "invocation_sequence": 17,
  "run_id": "run-20260907-181500",
  "resource_id": "model:orders",
  "resource_attempt_id": "97933c4aa29441cda133641345515e20",
  "operation_id": "c978e47367494051bdde68ad03e56db4",
  "statement_id": "5113ebc5afe247eb9c41dc0b27ef1a9a",
  "external_context": {
    "integration": {
      "name": "dagster",
      "run_id": "dagster-run-1",
      "job_name": "daily_models",
      "step_key": "sqlbuild_assets",
      "retry_number": 0,
      "partition_key": "2026-09-07"
    }
  },
  "payload": {
    "adapter": "snowflake",
    "duration_ms": 318.4,
    "query_id": "01b6f1c2-0000-0000-0000-000000000000",
    "sql_digest": "881b77b00a75e07936d7f20ea308a55e9ef98f2f1fd42c144a3a998d32094c1b"
  }
}
```

`event_id` is the immutable deduplication identity. `invocation_sequence` increases strictly in
publication order within one invocation; sort by it to reconstruct chronology across concurrent
workers. Unknown event names and future schema versions are retained as opaque envelopes.

## Correlation and privacy

Every fact has an invocation ID. Nested IDs identify a run, logical resource and attempt, non-SQL
operation, and SQL statement. Orchestrators may provide bounded JSON-compatible
`external_context`; the Dagster integration supplies run, job, step, retry, and partition values
when its execution context exposes them.

Lifecycle payloads exclude full SQL, parameter values, credentials, arbitrary user messages, and
raw process output. Command output and local logs can contain sensitive data and require an explicit
retention and access policy.

## Finding SQLBuild's statements in your warehouse

Every statement SQLBuild sends names the command, target and invocation it belongs to, so you can
find and cost a run in your warehouse's own query history. Statements inside a run also name the
run, statements a model, test or hook runs name that resource, and runs started by a job name the
job.

| Warehouse | Where the tags appear |
|-----------|-----------------------|
| Snowflake | `QUERY_TAG`, as JSON with `"app":"sqlbuild"` |
| BigQuery | Job labels prefixed `sqlbuild_`, such as `sqlbuild_run` and `sqlbuild_resource` |
| Databricks | Query tags prefixed `sqlbuild_`, with `app = sqlbuild` |
| ClickHouse | `query_id` starts with `sqlbuild-<run>-`; `log_comment` holds the tags as JSON |
| Postgres | `application_name` is `sqlbuild-<run>` |
| SQL Server | The program name is `sqlbuild-<run>` |

Outside a run, `<run>` is the invocation's ID.

SQLBuild keeps what your connection settings already set:

| Setting you set | What SQLBuild does |
|-----------------|--------------------|
| Snowflake `QUERY_TAG` in `session_parameters` | Keeps it under `session` in SQLBuild's tag, shortened if the tag would pass Snowflake's 2,000 characters |
| Postgres `application_name`, in the connection, `conninfo` or `PGAPPNAME` | Keeps it in front of `sqlbuild-<run>` |
| ClickHouse `query_id` | Keeps it at the start of each ID |
| ClickHouse `log_comment` | Leaves it in place of SQLBuild's tags |

BigQuery label values keep only lowercase letters, digits, `_` and `-`, up to 63 characters, and
other characters become `_`. Databricks tag values are cut to 128 characters. Postgres limits
`application_name` to 63 bytes, so SQLBuild shortens your part of it, never the run.

### Adding your own text to a build's tags

Set `query_tag` on a model, in a job's `[settings]`, or with `sqb build --query-tag`, and the
statements that build each SQL node carry your text. Python nodes (assets, loaders and checks)
don't carry it. `--query-tag` wins over a model's own `query_tag`, which wins over a job's. A SQL
test carries the text only when every node it covers has the same one.

| Warehouse | Where your text appears |
|-----------|-------------------------|
| Snowflake | `user` in `QUERY_TAG`, beside a session tag under `session` |
| BigQuery | The `user` job label |
| Databricks | The `sqlbuild_user` query tag |
| ClickHouse | `user` in `log_comment` |
| Postgres, SQL Server | Not shown; the session name only names the run |

The text is at most 128 characters. On a BigQuery target it must also be a label value: lowercase
letters a-z, digits, `_` and `-`, at most 63 characters. Text that breaks these rules fails with
`C262`: a model's `query_tag` when the project compiles, a job's or `--query-tag` when the build
plans.

## Failure semantics

A start without a terminal fact is unknown or presumed lost. Consumers must not fabricate success
or failure. Sink delivery is bounded and best effort; destination failure does not change successful
warehouse work, and successful delivery does not prove the command succeeded.

See [Recall](observability/recall.md) for the local history `sqb recall` queries, and
[Event sinks](observability/event-sinks.md) to export lifecycle and command-output records.
