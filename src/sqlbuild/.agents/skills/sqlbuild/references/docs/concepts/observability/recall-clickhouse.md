<!-- generated-by: sqlbuild skills -->

# Sharing Recall in ClickHouse

> Keep one Recall history for a team or CI in ClickHouse: users, grants, setup, retention and reading.

Online: https://sqlbuild.com/docs/concepts/observability/recall-clickhouse/

Point `write_connection` and `read_connection` at ClickHouse connections to share one Recall
history across local machines, CI, and scheduled production runs. You can inspect production builds,
audit failures, and output without access to the machine that ran them, and compare runs by
`target`, `git_revision`, or `sqlbuild_version`.

```toml
[connections.history_writer]
adapter = "clickhouse"
host = "${env:CLICKHOUSE_HOST}"
user = "recall_writer"
password = "${env:RECALL_WRITER_PASSWORD}"
database = "observability"

[connections.history_reader]
adapter = "clickhouse"
host = "${env:CLICKHOUSE_HOST}"
user = "recall_reader"
password = "${env:RECALL_READER_PASSWORD}"
database = "observability"

[recall]
write_connection = "history_writer"  # creates/upgrades the store on first write
read_connection = "history_reader"   # sqb recall query, schema, and output (SELECT only)
retention = "30d"
```

- Set `adapter = "clickhouse"` on the Recall connections when your project uses another warehouse
  adapter.
- Both keys can name the same connection if separate roles are unnecessary.
- Set only `read_connection` on a machine (such as a laptop) that queries shared production history
  while keeping its own runs in the local SQLite store. Each side resolves only its own connection,
  so unused credentials need not be set.

## Users and grants

Give the writer DDL privileges so the first command creates the store and later SQLBuild versions
upgrade it automatically, while keeping readers strictly `SELECT`-only:

```sql
CREATE USER recall_writer IDENTIFIED BY '...';
CREATE USER recall_reader IDENTIFIED BY '...';
GRANT CREATE DATABASE, CREATE TABLE, CREATE VIEW, DROP TABLE, ALTER ADD COLUMN, SELECT, INSERT
  ON observability.* TO recall_writer;
GRANT SELECT ON observability.* TO recall_reader;
```

`DROP TABLE` is required only so ClickHouse can replace views during upgrades; Recall never drops
data tables.

| Role | Grants | Behavior |
| --- | --- | --- |
| Full writer | Grants above | Creates the store on first write and upgrades it on newer versions |
| Insert-only writer | `SELECT`, `INSERT` | Writes to an existing store; prints DDL for an administrator when setup or upgrade is needed |
| Reader | `SELECT` | Runs `sqb recall query`, `schema`, and `output` read-only |

Read-only ClickHouse users (`SETTINGS readonly = 1`) work as readers using server defaults; other
readers run with `readonly = 2` and [SQLBuild's pinned ClickHouse settings](../adapters/clickhouse.md#settings-sqlbuild-pins).
If a user profile blocks a required setting, allow it in the profile or grant `readonly = 2`.

## Setup, upgrades, and concurrency

- **First write:** Creates the `database` (if missing) and its tables and views. Existing databases
  are used as-is.
- **Clusters:** Recall never uses `ON CLUSTER`. ClickHouse Cloud works out of the box; on a
  self-managed cluster without a `Replicated` default engine, pre-create the database with
  `ENGINE = Replicated(...)`.
- **Without DDL rights:** Commands still succeed. Recall prints the required DDL statements (or
  run `sqb recall schema --ddl`) and keeps writing to existing columns.
- **Mixed versions and concurrency:** Concurrent writers are safe—duplicate deliveries are
  deduplicated and conflicting rewrites appear in the `conflicts` view. Older SQLBuild versions
  never downgrade views created by newer versions.

## Retention and reading

Every table receives a ClickHouse TTL matching `retention` (SQL text is kept a week longer while
referenced). Views hide expired rows immediately; ClickHouse removes expired parts in the
background. If `retention` changes later, Recall prints the `ALTER TABLE … MODIFY TTL` statements
for an administrator rather than mutating TTLs automatically.

`sqb recall query`, `schema`, and `output` run ClickHouse SQL against `read_connection`. With
`--json`, output includes ClickHouse's `rows_read`, `bytes_read`, and `query_id`.
