<!-- generated-by: sqlbuild skills -->

# sqb janitor

> Archive and then delete stale warehouse relations.

Online: https://sqlbuild.com/docs/cli/janitor/

## Contents

- Run a janitor job
- Usage
- Flags
- Lifecycle
- Cleanup phases
- Safety
- Configuration
- Output and audit record
- Examples

`sqb janitor` cleans up warehouse relations your project no longer builds. It never drops a live
relation directly: it renames stale relations to an archive name first, then drops expired
archives once their retention window passes, prompting for confirmation before changing anything.

```bash
sqb janitor
```

```text
Archiving 3 relations...
  1/3  archived  analytics.old_orders -> analytics._sqb_archive__20261022t101500z__old_orders        OK  0.21s
  ...
Deleting 1 expired archive...
  1/1  deleted   analytics._sqb_archive__20261001t080000z__old_inventory  OK  0.12s

✓ Janitor completed  archived 3, deleted 1, pruned 0  (0.81s)
```

Janitor is disabled until `enabled = true` is set under [`[janitor]`](#configuration). To run it
on a schedule via `sqb server`, define a
[janitor job](../concepts/orchestration/jobs.md#clone-and-janitor-jobs).

## Run a janitor job

`sqb janitor --job <name>` does the cleanup a run of that janitor job does: it uses the job's
`[janitor]` values and, when the job lists `targets`, cleans up the active target if it is one of
them or else the job's only target. Flags you give override the job's values. It still asks for
confirmation unless you pass `--auto-approve`.

```bash
sqb janitor --job weekly_cleanup_job
sqb janitor --job weekly_cleanup_job --retention-days 30
```

Naming a build or clone job, a job that isn't declared, or a `--target` the job doesn't list is
refused before anything changes.

## Usage

```bash
sqb janitor [flags]
```

## Flags

| Flag | Description |
| --- | --- |
| `--job <name>` | Run a janitor job's cleanup with its settings and target ([Run a janitor job](#run-a-janitor-job)) |
| `--target <name>` | Clean another configured target using its connection and schemas |
| `--as <name>` | Preview another target's cleanup through the active connection (read-only; incompatible with `--auto-approve`) |
| `--auto-approve` | Execute without interactive confirmation |
| `--retention-days N` | Override `retention_days` for this run |
| `--direct-state-history-versions N` | Override retained state-history rows per identity |
| `--keep-in-use` | Skip archiving relations read within `in_use_window` ([Relations in use](#relations-in-use)) |
| `--drop-old-name-view <name>` | Drop a [compatibility view](../concepts/models/migrations.md#old-names) early (repeatable; `C503` if none recorded) |
| `--verbose`, `-v` | Show all preview entries and every skipped object with its reason |
| `--json` | Emit plan and result JSON on stdout (preview/prompt/progress go to stderr) |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `query_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |

## Lifecycle

A relation is **stale** when it sits in a project target schema, is not produced by the current
project, is tracked by SQLBuild (when `delete_tracked_only = true`, the default), and matches no
`exclude_patterns` entry. SQLBuild state tables and SQLLoad tables (`_sqlload_*`, `__sqlload_*`,
`*__sqlload_staging_*`, `*__sqlload_deletes`) are never touched.

1. **Archive:** After `retention_days` (default `14`), renames the relation in place to
   `_SQB_ARCHIVE__<UTC timestamp>__<original name>` (zero data copy; preserves table type, grants,
   and time travel; long names are hash-shortened).
2. **Delete:** After `archive_retention_days` (default `14`, read from the archive's timestamp),
   drops the archive. Setting both to `0` archives and deletes in one run.

**Relation age** comes from warehouse metadata (`INFORMATION_SCHEMA.TABLES` on Snowflake,
`DESCRIBE DETAIL` / `INFORMATION_SCHEMA` on Databricks, `__TABLES__` on BigQuery). On adapters
without reliable write timestamps (PostgreSQL, SQL Server, DuckDB, MotherDuck), relations are
skipped unless `retention_days = 0`.

To restore an archive before deletion, rename it back (check the [audit record](#audit-record) if
its name was hash-shortened).

## Cleanup phases

Each run executes in order:

1. Archive stale relations.
2. Delete expired archives.
3. Drop expired (or `--drop-old-name-view`) [compatibility views](../concepts/models/migrations.md#old-names)
   (only if the relation is still SQLBuild's view; never archived as stale).
4. Drop expired query artifacts.
5. Drop abandoned [review schemas](#review-schemas).
6. Prune state history (`_sqlbuild_fingerprints`, `_sqlbuild_source_freshness`,
   `_sqlbuild_consumption`, `_sqlbuild_audit_results`, `_sqlbuild_resource_costs`) to the latest
   `direct_state_history_versions` (default `20`) in each schema the project writes to and in the
   schema holding SQLBuild's own tables (such as `default_schema` when `schema = "preserve"`).

### Review schemas

Leftover [`sqb review`](review.md) schemas older than 24 hours with a valid review
ownership marker are dropped automatically; active reviews and unmarked schemas are untouched.

## Safety

- **Explicit confirmation** required unless `--auto-approve` is passed.
- **Strict matching:** Only exact `_SQB_ARCHIVE__...` names in project schemas are deleted, and
  unusual/colliding identifiers are skipped.
- **Pending `migrate_from` origins** are preserved until the new model builds.
- **Source schemas** are skipped. In direct mode, a source schema that is also a build schema
  blocks the janitor, which fails with `C504` naming each blocked schema and its sources.
- **Loader schema** is skipped (see below).
- **Version match:** Run the same SQLBuild version as your builds so compatibility views are
  recognized.

### Loader schema

A target's `loader_schema` that is neither its `schema` nor its `default_schema` belongs to the
loaders, and often to the role behind `loader_connection`. The janitor runs no `DELETE`, `DROP` or
rename there and lists it under skipped schemas, models placed in it included. Set
`prune_loader_schema = true` under `[janitor]` to prune loaders' fingerprint history there to
`direct_state_history_versions`, through `loader_connection` when the target sets one.

### Relations in use

Before archiving, janitor checks warehouse query history over `in_use_window` (default `7d`) and
lists queried relations with their readers (including reads through views, flagging stale tables as
`frozen since <date>, still in use`).

By default, in-use relations are still archived (the prompt shows how many are in use). Pass
`--keep-in-use` or set `keep_in_use = true` to skip archiving them (`Kept (in use)`). When
`keep_in_use` is enabled and usage cannot be checked completely, janitor stops with `C503` without
archiving anything.

| Adapter | Usage source | Required grants | Caveats |
| --- | --- | --- | --- |
| Snowflake | `ACCOUNT_USAGE.ACCESS_HISTORY`, `QUERY_HISTORY`, `OBJECT_DEPENDENCIES` | `SNOWFLAKE.GOVERNANCE_VIEWER` and `SNOWFLAKE.OBJECT_VIEWER` (or `IMPORTED PRIVILEGES` on `SNOWFLAKE`) | Enterprise edition; ~3h lag |
| BigQuery | `<project>.region-<loc>.INFORMATION_SCHEMA.JOBS` | `bigquery.jobs.listAll`, `bigquery.jobs.create` | 180-day history |
| Databricks | `system.access.table_lineage` | `USE CATALOG`, `USE SCHEMA`, `SELECT` on `system.access.table_lineage` | Unity Catalog; 1-year history |
| ClickHouse | `system.query_log` | `SELECT` on `system.query_log` | Connected server only |
| Other adapters | Unavailable | — | Usage check skipped (or `C503` with `keep_in_use`) |

### What counts as a read

- **Snowflake:** Direct and transitive view reads count; queries SQLBuild runs for a model,
  test or hook and `CREATE ... CLONE` are excluded. Without `OBJECT_VIEWER`, view chains are not
  followed.
- **BigQuery:** Successful query jobs in the same project count (cached queries, cross-project
  jobs, and snapshot/clone jobs may not appear).
- **Databricks:** Unity Catalog read lineage events count (including views/underlying tables,
  clones, and SQLBuild reads; subject to lineage inference lag).
- **ClickHouse:** Logged `SELECT`/`INSERT` queries on the connected server count (excludes
  metadata-only queries and other cluster replicas—multi-replica clusters fail `C503` under
  `keep_in_use`).

## Configuration

```toml
[janitor]
enabled = true
retention_days = 14
archive_retention_days = 14
delete_tracked_only = true
exclude_patterns = ["audit_*", "tmp_*"]
in_use_window = "7d"
keep_in_use = false
```

See [Configuration reference](../concepts/project-configuration.md#janitor) for all keys. On
Snowflake, BigQuery, and Databricks, actions run concurrently up to the target's
[`concurrency`](../concepts/project-configuration.md#target-concurrency).

## Output and audit record

Previews cap each section at 10 items unless `--verbose` is passed. With `--json`, stdout emits
`status` (`completed`, `failed`, `cancelled`, `blocked`, `nothing_to_do`, `previewed`,
`disabled`), `plan` (with per-relation `in_use`), `usage_check`, `result`, and `error`.

### Audit record

Every archive and delete appends a row to `_sqlbuild_janitor_events` in the affected schema with
the original name, archive name, timestamp, and invocation ID (useful for mapping hash-shortened
archive names back when restoring).

## Examples

```bash
sqb janitor                        # preview and prompt
sqb janitor --auto-approve         # apply without prompting
sqb janitor --as prod              # read-only preview of prod via active connection
sqb janitor --target prod          # clean prod target
sqb janitor --keep-in-use          # skip relations queried within in_use_window
```
