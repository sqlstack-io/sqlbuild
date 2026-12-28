<!-- generated-by: sqlbuild skills -->

# SQL Server

> Microsoft SQL Server adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/sqlserver/

## Contents

- Connection config
- Table layout
- Typed constants
- Declaring text columns
- Shared connections across targets
- Functions in unit tests

The SQL Server adapter is in beta: builds, tests and plans work, but it has had less production use so far. Please [report issues](https://github.com/sqlstack-io/sqlbuild/issues).

Install the SQL Server extra for Microsoft's `mssql-python` driver. It includes the driver binaries for macOS 15 or later, Linux x64 or ARM64 with glibc 2.28 or later, and Windows x64.

```bash
pip install 'sqlbuild[sqlserver]'
# or
uv pip install 'sqlbuild[sqlserver]'
```

SQLLoad can't write to SQL Server yet, so compile refuses a SQL Server project that declares a
[load](../sources.md#loads) or a [`@loader`](../python-nodes/loaders.md).

## Connection config

```toml
adapter = "sqlserver"
default_target = "dev"

[connections.sqlserver]
host = "db.example.com"
port = 1433
user = "analytics"
password = "${ENV:MSSQL_PASSWORD}"
database = "my_database"

[targets.dev]
connection = "sqlserver"
database = "my_database"
schema = "analytics_dev"
```

| Field | Description |
|-------|-------------|
| `host` | SQL Server hostname (default: `localhost`). Without a named instance, `localhost`, `.` and `(local)` connect to `127.0.0.1` and verify a certificate for `localhost`; use `::1` for a server that listens only on IPv6. Also accepts `server` as an alias. |
| `port` | SQL Server port (default: `1433`) |
| `user` | Required database user. Also accepts `username` as an alias. |
| `password` | Database password. Use an empty string for a blank password, not `null`. |
| `database` | Database name (default: `master`). |
| `login_timeout` | Seconds a connection attempt waits before it fails (default: `30`) |
| `table_index` | Index of new model tables whose `sqlserver (...)` block sets none: `clustered_columnstore` (default) or `heap`. See [Table layout](#table-layout). |
| `encrypt` | `true` (default), `"on"` and `"required"` require TLS. `false` and `"off"` let the server decide whether to encrypt the session. |
| `trust_server_certificate` | `false` (default) verifies the certificate for an encrypted connection. `true` skips verification. |

Run `sqb debug` to check the TLS settings and test the connection. If certificate verification fails, check that `host` matches the certificate and that your system trusts its issuer. For a trusted local server with a self-signed certificate, set `trust_server_certificate = true` and leave encryption on. This keeps traffic encrypted but does not verify the server's identity.

When SQLBuild uses `mssql-python` first, it disables pooling for the process so closing a connection logs out. If your application already configured or used the driver, SQLBuild keeps your pooling settings.

SQL Server supports schema-only, full-row, and bounded `sqb diff` comparisons.

## Table layout

SQLBuild gives every new table, incremental and snapshot model a clustered columnstore index, which
compresses each column and lets SQL Server scan it in batches. Set `index` in a model's
`sqlserver (...)` block to choose another layout:

```sql
MODEL (
  description 'Current plan for each customer.',
  materialized snapshot,
  unique_key [customer_id],
  snapshot_strategy check,
  check_columns [plan],
  sqlserver (index 'heap'),
);
```

| `index` | New table |
|---------|-----------|
| `'clustered_columnstore'` (default) | Clustered columnstore index `sqb_columnstore` |
| `'heap'` | No index |
| `[order_id, ...]` | Clustered rowstore index `sqb_clustered` on the listed columns |

To change the default for every model on a target, set `table_index = "heap"` on the target's
connection. A model's `sqlserver (...)` block still wins.

Prefer `heap` or a rowstore index for small lookup tables and for models whose builds update many
rows, such as `merge` incremental models and snapshots that close many versions per run.

### When SQL Server refuses columnstore

A build fails with `A720` when the server can't create the columnstore index, and drops the table
it was creating. SQL Server refuses columnstore for:

- columns of a type columnstore can't hold, such as `xml`, `geography` and `sql_variant`;
- editions and Azure SQL Database service tiers without columnstore indexes.

The error repeats SQL Server's reason. Set `sqlserver (index 'heap')` on the model, or
`table_index = "heap"` on the connection, and build again.

### Details

- SQLBuild sets the index when it creates a table. A table built before keeps its layout until
  SQLBuild rebuilds it, such as after its query changes or with `--full-refresh`.
- Changing a model's `sqlserver (...)` block rebuilds a table model. Incremental and snapshot models
  keep their existing table and warn `PHYSICAL_LAYOUT_PENDING` until a `--full-refresh`, which loses
  snapshot history.
- A [model migration](../models/migrations.md) copies the old table's clustered index onto
  the new one.
- Tables SQLBuild uses only during a build, such as change sets and staged inputs, stay heaps.

## Typed constants

SQL Server supports scalar and parenthesized `value_list` constants. Strings use Unicode literals where required, and objects render through a JSON expression such as:

```sql
JSON_QUERY(N'{"GB":"Great Britain"}')
```

SQL Server has no supported first-class native array expression. Any list or set that resolves to `render_as array`, whether through its declaration or `[constants].collection_rendering`, fails at compile time. SQLBuild does not silently substitute a value list or quoted JSON string.

See [Collections and Rendering](../constants/collections-and-rendering.md#native-array-rendering) for declarations, rendering precedence, and the cross-adapter matrix.

## Declaring text columns

A seed or model column declared as a bare `VARCHAR`, `STRING` or `TEXT` is stored as
`NVARCHAR(MAX)`, so values of any length load. Declare a width to keep it.

```yaml
columns:
  - {name: tier, type: VARCHAR}     # stored as nvarchar(max)
  - {name: code, type: VARCHAR(8)}  # stored as varchar(8)
```

Details:

- An existing incremental table whose column has another text type, such as `varchar`, keeps that
  type until a `--full-refresh` rebuilds the table.
- With `contract enforced`, the stored `nvarchar(max)` satisfies the bare declaration.
- Model contracts count `CHAR`, `NCHAR`, `NTEXT`, `NVARCHAR`, `TEXT` and `VARCHAR` of any length as
  one type, so `K002` reports no text length or Unicode difference. Tables, incremental models and
  snapshots check each value as below; a view keeps its query's text type. A number or date
  declared as text is a `K002`.
- A source column's declared type is still cast as written.
- Model text that its column can't hold unchanged fails the build, naming the column, its type and
  one value. This covers longer text, trailing spaces that wouldn't fit, and characters a `varchar`
  column would replace, such as `Ω`. Widen the column or its declared type, or run
  `--full-refresh`.
- An incremental append of longer text into an existing column fails on the first value that
  doesn't fit, and stores nothing.

## Shared connections across targets

```toml
adapter = "sqlserver"

[connections.sqlserver]
host = "db.example.com"
user = "analytics"
password = "${ENV:MSSQL_PASSWORD}"
database = "analytics"

[targets.prod]
connection = "sqlserver"
database = "analytics"
schema = "prod"

[targets.dev]
connection = "sqlserver"
database = "analytics"
schema = "dev"
```

## Functions in unit tests

SQL Server has no session-scoped functions, so `sqb test` calls the built function. Run `sqb build`
before testing a new or changed function. See [Functions in `sqb test`](../testing-reference.md#functions-in-sqb-test).
