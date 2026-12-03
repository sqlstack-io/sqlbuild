<!-- generated-by: sqlbuild skills -->

# Execution history

> Store and query lifecycle events and run history from Python, with SQLite locally or PostgreSQL when deployed.

Online: https://sqlbuild.com/docs/concepts/observability/execution-history/

## Contents

- Public contracts
- Local SQLite
- Deployed PostgreSQL

Execution history is a Python API (`sqlbuild.execution_history`) for storing SQLBuild lifecycle
events in SQLite or PostgreSQL and querying run state from your own application.

To inspect past CLI runs, use [Recall](recall.md) and
[`sqb recall`](../../cli/recall.md) instead—it is enabled automatically and requires no code.

`LifecycleEventLogStorage` stores immutable lifecycle events as they arrive. `RunStorage` serves
run state projected from those events. Neither stores logs or command output.

## Public contracts

- **`LifecycleEventLogStorage`** provides `append_event`, `append_events`, `get_events`, schema
  methods (`get_schema_version`, `upgrade_schema`), `close`, `dispose`, and context management.
- **`RunStorage`** provides `get_run`, `get_runs`, `project`, `rebuild_from_events`, schema and
  lifecycle methods, and context management.
- The concrete SQLite and PostgreSQL backends also provide transactional `append_and_project`,
  `reconcile`, and `check_health`.

Each stored event gets a strictly increasing `storage_order`, an opaque `cursor`, and UTC
`received_at`. Pages return in ascending `storage_order` (default limit `100`, max `1000`). Treat
cursors as opaque tokens; they stay valid across filter changes.

`EventFilter` filters by invocation ID, run ID, `event_types` or `EventFamily` (mutually
exclusive), producer, and inclusive time bounds. `RunFilter` filters by invocation, status, and
inclusive creation bounds.

Run projection applies events in `storage_order`. A run with no terminal event has
`RunStatus.UNKNOWN` and `is_complete=False`; if multiple terminal events exist, the last stored
terminal wins. Incremental projection and `rebuild_from_events` produce identical results.

## Local SQLite

The CLI does not open this backend automatically; construct it explicitly when your application
needs local storage:

```python
from pathlib import Path

from sqlbuild.execution_history import EventFilter, RunFilter
from sqlbuild.sqlite_history import SQLiteExecutionHistory

with SQLiteExecutionHistory(project_dir=Path(".")) as history:
    assert history.check_health()

    cursor = None
    while True:
        page = history.get_events(
            event_filter=EventFilter(run_id="RUN_ID"),
            after_cursor=cursor,
        )
        for stored in page.records:
            print(stored.storage_order, stored.event)
        if not page.has_more:
            break
        cursor = page.next_cursor

    for run in history.get_runs(run_filter=RunFilter()).records:
        print(run.run_id, run.status, run.is_complete)
```

Pass `project_dir` to use `<project_dir>/.sqlbuild/history.sqlite3` (default: current directory),
or `path` for an exact file or `":memory:"` (do not pass both). Startup creates or upgrades the
schema and reconciles run projections; it refuses unknown future schema versions.

SQLite is a host-local backend, not a shared deployment coordination service.

## Deployed PostgreSQL

Install `sqlbuild[postgres]` in deployed processes and construct `PostgresExecutionHistory`
explicitly with a DSN resolved from a secret:

```python
import os
from datetime import UTC, datetime

from sqlbuild.execution_history import EventFilter
from sqlbuild.observability import create_lifecycle_event, invocation_scope, run_scope
from sqlbuild.postgres_history import PostgresExecutionHistory

occurred_at = datetime(2026, 9, 2, 10, 15, tzinfo=UTC)
with invocation_scope("deployment-20260902-1015"):
    with run_scope("run-20260902-1015"):
        run_started = create_lifecycle_event(
            event_type="run_started",
            event_id="run-20260902-1015-started",
            occurred_at=occurred_at,
            payload={"run_kind": "build", "selected_count": 12},
        )

with PostgresExecutionHistory(os.environ["SQLBUILD_HISTORY_DSN"]) as history:
    first = history.append_and_project((run_started,))[0]
    retry = history.append_event(run_started)
    assert retry.storage_order == first.storage_order

    page = history.get_events(
        event_filter=EventFilter(run_id="run-20260902-1015"),
        after_cursor=None,
    )
    checkpoint = page.next_cursor

# Resume in a later process after that exact global position.
with PostgresExecutionHistory(os.environ["SQLBUILD_HISTORY_DSN"]) as history:
    later = history.get_events(
        event_filter=EventFilter(run_id="run-20260902-1015"),
        after_cursor=checkpoint,
    )
```

**Operational notes:**

- **Secrets:** SQLBuild never logs or includes the DSN in exceptions or `repr`.
- **Idempotency:** Retrying an event with the same deterministic `event_id` and identical content
  returns the existing record; different content with the same ID raises `IntegrityConflictError`.
  If a connection drops mid-commit, reconnect and retry with the same event ID and content.
- **Migrations and backups:** Startup runs forward-only schema migrations and reconciles
  projections. Keep all deployed instances on the same SQLBuild version during rollout. Back up
  `sqlbuild_lifecycle_event_log` and `sqlbuild_storage_migrations`; `sqlbuild_run_projection` can
  be rebuilt with `reconcile()`. PostgreSQL performs no automatic retention or archival.

See [Observability](../observability.md) for the lifecycle event envelope, correlation,
and failure semantics.
