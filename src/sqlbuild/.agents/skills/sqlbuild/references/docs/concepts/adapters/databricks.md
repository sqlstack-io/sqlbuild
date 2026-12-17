<!-- generated-by: sqlbuild skills -->

# Databricks

> Databricks adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/databricks/

## Contents

- Connection config
- Loading data
- Session initialization
- Reading tables outside Databricks
- Functions in unit tests

The Databricks adapter is in beta: builds, tests and plans work, but it has had less production use so far. Please [report issues](https://github.com/sqlstack-io/sqlbuild/issues).

Install the Databricks SQL connector and SDK with the `databricks` extra:

```bash
pip install 'sqlbuild[databricks]'
# or
uv pip install 'sqlbuild[databricks]'
```

## Connection config

```toml
adapter = "databricks"
default_target = "dev"

[connections.workspace]
server_hostname = "my-workspace.cloud.databricks.com"
http_path = "/sql/1.0/warehouses/abc123"
token = "dapi_my_access_token"
catalog = "my_catalog"

[targets.dev]
connection = "workspace"
database = "my_catalog"
schema = "my_schema"
```

| Field | Description |
|-------|-------------|
| `server_hostname` | Databricks workspace hostname (required) |
| `http_path` | SQL warehouse or cluster HTTP path (required) |
| `token` | Personal access token. Omit it for OAuth. |
| `client_id`, `client_secret` | Service principal application ID and OAuth secret. Set both instead of `token`. |
| `catalog` | Unity Catalog catalog the session starts in (required) |
| `schema` | Schema the session starts in, when it exists (optional) |
| `volume` | Unity Catalog volume loads stage their files in, as `CATALOG.SCHEMA.VOLUME` (required to load data) |

By default, models build in the target's `database` (the catalog) and `schema`.

For machine-to-machine OAuth, replace the `token` line with these two settings:

```toml
client_id = "${ENV:DATABRICKS_CLIENT_ID}"
client_secret = "${ENV:DATABRICKS_CLIENT_SECRET}"
```

Use `server_hostname` instead of `host`. For `http_path`, copy the full HTTP path from the warehouse connection details, not just the `warehouse_id`.

## Loading data

`load:` sources and `@loader` nodes stage their files in the connection's `volume`, then
`COPY INTO` the table from there, as SQLLoad's own Databricks target does. SQLBuild `PUT`s each
file from a temporary file on the machine running the build and removes it after its batch
commits. The user or service principal needs `READ VOLUME` and `WRITE VOLUME` on the volume. Without a `volume`, a
load fails with the reason.

## Session initialization

On connect, SQLBuild runs `USE CATALOG` with the connection's `catalog`, then `USE SCHEMA` with its
`schema` when that schema exists.

## Reading tables outside Databricks

Databricks may upgrade Unity Catalog managed tables, including new tables when they are created,
whichever tool creates them. The upgrade turns on Delta table features such as v2 checkpoints, row
tracking and in-commit timestamps. Rows don't change, but a reader that doesn't support a feature
can't read the table.

To see a table's features, describe it and read the `tableFeatures` column:

```sql
DESCRIBE DETAIL my_catalog.my_schema.orders;
```

| Feature | Blocks | Readers that can't read the table |
|---------|--------|-----------------------------------|
| `v2Checkpoint` | Readers and writers | BigQuery (BigLake), Delta Lake before 3.0, Python `deltalake` before 1.7.0, Databricks Runtime before 13.3 LTS |
| `rowTracking` | Writers only | None |
| `inCommitTimestamp` | Writers only | None |

When such a reader must read a table, drop `v2Checkpoint` from it, and any other reader feature
the reader doesn't support:

```sql
ALTER TABLE my_catalog.my_schema.orders DROP FEATURE v2Checkpoint;
```

Details:

- `DROP FEATURE` needs Databricks Runtime 16.3 or later. It conflicts with concurrent writes, so
  run it while no build writes the table.
- Automatic upgrades don't turn a dropped feature on again for that table. A build that creates
  the table again can get the feature again, so drop it after each such build.
- Row tracking can't be dropped. It blocks only writers that don't support it.
- Databricks lists the features it may turn on in its
  [automatic upgrades documentation](https://docs.databricks.com/aws/en/tables/automatic-upgrades).

## Functions in unit tests

`sqb test` creates each SQL UDF and table function the selected tests call as a session
`TEMPORARY FUNCTION __sqb_test__<name>`. Python UDFs cannot be temporary, so tests call the built
Python function. See [Functions in `sqb test`](../testing-reference.md#functions-in-sqb-test).
