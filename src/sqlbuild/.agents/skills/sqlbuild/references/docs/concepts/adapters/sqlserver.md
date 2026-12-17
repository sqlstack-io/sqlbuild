<!-- generated-by: sqlbuild skills -->

# SQL Server

> Microsoft SQL Server adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/sqlserver/

## Contents

- Connection config
- Typed constants
- Declaring text columns
- Shared connections across targets
- Functions in unit tests

The SQL Server adapter is in beta: builds, tests and plans work, but it has had less production use so far. Please [report issues](https://github.com/sqlstack-io/sqlbuild/issues).

SQL Server requires the optional `pymssql` dependency:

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
host = "localhost"
port = 1433
user = "sa"
password = "my_password"
database = "my_database"

[targets.dev]
connection = "sqlserver"
database = "my_database"
schema = "analytics_dev"
```

| Field | Description |
|-------|-------------|
| `host` | SQL Server hostname (default: `localhost`). Also accepts `server` as an alias. |
| `port` | SQL Server port (default: `1433`) |
| `user` | Database user (default: `sa`). Also accepts `username` as an alias. |
| `password` | Database password |
| `database` | Database name (default: `master`). Also accepts `dbname` as an alias. |
| `login_timeout` | Seconds a connection attempt waits before it fails (default: `30`) |

SQLBuild passes these fields to `pymssql.connect()` ([pymssql documentation](https://pymssql.readthedocs.io/en/stable/ref/pymssql.html)). The target remains authoritative for database and schema qualification.

SQL Server supports schema-only, full-row, and bounded `sqb diff` comparisons.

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
- A source column's declared type is still cast as written.

## Shared connections across targets

```toml
adapter = "sqlserver"

[connections.sqlserver]
host = "localhost"
user = "sa"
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
