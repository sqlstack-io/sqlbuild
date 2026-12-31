<!-- generated-by: sqlbuild skills -->

# DuckDB

> DuckDB adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/duckdb/

## Contents

- Connection config
- In-memory databases
- Extensions and settings
- Time zone
- Attaching additional databases
- File paths in SQL
- Schema names
- Functions in unit tests
- Upgrading from DuckDB 1.x

DuckDB is included as a core dependency. No extra installation needed. SQLBuild requires DuckDB 2.0
or later; see [Upgrading from DuckDB 1.x](#upgrading-from-duckdb-1x).

## Connection config

```toml
adapter = "duckdb"
default_target = "dev"

[connections.local]
database = "my_project.duckdb"

[targets.dev]
connection = "local"
schema = "dev"
```

| Field | Description |
|-------|-------------|
| `database` | Required. Path to the DuckDB database file, or `:memory:` for a throwaway in-memory database. A connection without it fails with `A701`. |
| `extensions` | List of DuckDB extensions to install and load on connect. |
| `settings` | Key-value pairs passed as `SET` statements on connect. |
| `attach` | List of additional databases to attach. |

## In-memory databases

```toml
[connections.local]
database = ":memory:"
```

An in-memory database lasts as long as the `sqb` process. Every connection, concurrent worker and
build in that process that uses the same connection uses the same database, so models, cursors and
run history carry over between them. Targets on the same `:memory:` connection share one database,
as they would share a database file. A target on another connection, or with its own inline
connection settings, gets its own, and so does another project. When the process exits, the data
is gone, and the next command starts empty.

Each in-memory database stays open until the process exits, so a long-running process that serves
many projects should use database files instead.

## Extensions and settings

```toml
[connections.local]
database = "my_project.duckdb"
extensions = ["httpfs", "parquet"]

[connections.local.settings]
memory_limit = "4GB"
```

## Time zone

SQLBuild runs every DuckDB session in UTC, whatever the machine's time zone. `now()`,
`current_date` and `TIMESTAMPTZ` values in model SQL and in `sqb query` output are UTC, and so is
the run time a snapshot stamps in `valid_from` and `valid_to`.

Cursor bounds are UTC too, so a `TIMESTAMPTZ` cursor selects the same window on every machine.
To show local time, convert in SQL, for example `ordered_at AT TIME ZONE 'America/New_York'`.

A `TimeZone` key in `settings` replaces UTC for the session. Cursor windows on `TIMESTAMPTZ`
columns then follow that zone and can skip rows at a window's edge, so leave it out of projects
with `TIMESTAMPTZ` cursors.

## Attaching additional databases

```toml
[connections.local]
database = "my_project.duckdb"

[[connections.local.attach]]
path = "external_data.duckdb"
alias = "external"
read_only = true
```

A relative `path` of a DuckDB or SQLite file is relative to the project directory, like `database`,
and a path starting with `~/` is relative to your home directory. This also applies to `attach`
entries that come from a dbt profile: they resolve from the SQLBuild project directory, not from
the dbt project or the working directory.
Every connection of a command attaches it once: connections to the same project database share the
attachment.

## File paths in SQL

```sql
SELECT * FROM read_csv('data/orders.csv')
```

A relative file path in SQL is relative to the project directory, wherever you run `sqb` from. This
covers model SQL, hooks, tests, audits and `sqb query`, and these forms:

- The first argument of a file function, such as `read_csv`, `read_parquet`, `read_json` or `glob`,
  or a list of paths, such as `read_parquet(['a.parquet', 'b.parquet'])`.
- A quoted file after `FROM` or `JOIN`, such as `FROM 'data/orders.parquet'`.
- The file of `COPY ... TO` and `COPY ... FROM`, and the database file of `ATTACH`.

Compiled SQL in `target/compiled` and run history show the path as written. On a server, a
location's runs resolve paths from that location's project directory.

A path in model SQL that SQLBuild can't resolve stops `sqb compile` with `P030`:

| SQL | Result |
|-----|--------|
| `read_csv('data/orders.csv')` | Read from `data/orders.csv` in the project directory. |
| `read_csv('/srv/data/orders.csv')`, `read_csv('~/orders.csv')`, `read_csv('s3://bucket/orders.csv')` | Read as written. |
| `read_csv('data/' \|\| name)`, `read_csv(getvariable('file'))` | `P030`. Write the path as a string literal relative to the project directory, or as an absolute path. |

Where each adapter reads a relative file path in SQL:

| Adapter | Relative file paths |
|---------|---------------------|
| DuckDB, MotherDuck | From the project directory. |
| ClickHouse (`file()`), PostgreSQL (`COPY ... FROM`), SQL Server (`OPENROWSET`) | On the warehouse server, as the warehouse resolves them. |

Details:

- A view stores the full path of the files it reads. After you move the project directory, build
  the views that read files again.
- A path in an escape string, such as `E'orders.csv'`, also stops compile with `P030`.
- When the connection's `settings` set `file_search_path`, DuckDB searches those folders for relative
  paths at run time. SQLBuild then leaves them as written, and a path built by an expression doesn't
  stop compile.
- In hooks, tests, audits and `sqb query`, a path that isn't a string literal is read from the folder
  you run `sqb` from.

## Schema names

DuckDB names the database it opens after the file name up to its first dot, so
`my_project.duckdb` and `my_project.v2.duckdb` are both `my_project`, and an in-memory database is
`memory`. An attached DuckDB or SQLite file takes its `alias`, or its file name up to the first
dot. Every connection also has the databases `system` and `temp`.

A model or seed schema cannot have the name of one of those databases, in any case: DuckDB cannot
tell whether `my_project.orders` means the schema `my_project` or the database `my_project`, so the
build would fail partway through. A source that sets no `database` cannot read such a schema
either when a model or seed writes it into the connection's own database. `sqb compile` and
`sqb build` stop with `S107` before they connect. To fix it, do one of these:

- Rename the schema.
- Rename the database file, or set a different `alias` on the attached database.
- For a source, set `database` to the database that holds it.

A model or seed that sets `database` is not checked, because SQLBuild writes its full name. A
source whose schema no model or seed writes reads that database's `main` schema, for example
`schema: external` for a table in the attached database `external`.

## Functions in unit tests

`sqb test` copies each SQL UDF and table function the selected tests call into a `CREATE TEMP
MACRO` on every test connection, called as `temp.main.<name>`, so tests use the current project
definition without a build. Python UDFs are registered on each test connection. See [Functions in `sqb test`](../testing-reference.md#functions-in-sqb-test).

## Upgrading from DuckDB 1.x

DuckDB 2.0 writes new database files in a storage format
that DuckDB 1.x cannot open, so a database file SQLBuild creates can only be read by DuckDB 2.0
clients. A file that already exists keeps its storage version, so a file created by DuckDB 1.x
stays readable by 1.x. To create a new file that 1.x can read, create it before the first build
with an explicit storage version, for example
`duckdb my_project.duckdb -storage-version v1.5.0 -c "SELECT 1"`.

When you upgrade from DuckDB 1.x, check models for SQL that runs differently on 2.0. SQLBuild runs
model SQL as written:

- Arrow lambdas such as `list_filter(xs, x -> x > 0)` are rejected by default. Write
  `list_filter(xs, lambda x: x > 0)` instead. DuckDB 2.1 removes the arrow syntax.
- `~` and `!~` match a regular expression anywhere in the string, as in PostgreSQL, so
  `'abc' ~ 'b'` is true. Use `regexp_full_match` for a match of the whole string.
- `MERGE` fails when one target row matches several source rows, instead of picking one. Keep
  an incremental model's new rows unique on its `unique_key`.
- An untyped `NULL`, as in `SELECT NULL AS discount`, creates a column of type `"NULL"` that
  rejects later non-null values. Cast it, for example `CAST(NULL AS DECIMAL(18, 2)) AS discount`.
- Integer division `//` and modulo `%` by zero raise an error instead of returning `NULL`. Wrap
  the expression in `TRY(...)` to get `NULL`.
