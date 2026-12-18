<!-- generated-by: sqlbuild skills -->

# PostgreSQL

> PostgreSQL adapter configuration for SQLBuild.

Online: https://sqlbuild.com/docs/concepts/adapters/postgres/

PostgreSQL requires the optional `psycopg` dependency:

```bash
pip install 'sqlbuild[postgres]'
# or
uv pip install 'sqlbuild[postgres]'
```

## Connection config

```toml
adapter = "postgres"
default_target = "dev"

[connections.postgres]
host = "localhost"
port = 5432
user = "my_user"
password = "my_password"
dbname = "my_database"

[targets.dev]
connection = "postgres"
database = "my_database"
schema = "analytics_dev"
```

| Field | Description |
|-------|-------------|
| `host` | PostgreSQL server hostname (default: `localhost`) |
| `port` | PostgreSQL server port (default: `5432`) |
| `user` | Database user |
| `password` | Database password |
| `dbname` | Database name |
| `sslmode` | Use `require` to require TLS or `verify-full` to also verify the certificate chain and server hostname. |
| `connect_timeout` | Seconds a connection attempt waits before it fails (default: `30`, unless `conninfo`, `PGCONNECT_TIMEOUT` or a `service` file sets it) |
| `temporary_test_functions` | `false` stops `sqb test` from creating session-temporary (`pg_temp`) copies of project SQL functions, so tests call the built functions. Use it behind a transaction-mode pooler such as PgBouncer, where later statements can run in a session without the copies (default: `true`) |
| `role` | A role to switch to with `SET ROLE` after signing in. The name is quoted, so write it exactly as the database spells it: it isn't folded to lower case. Use it on a direct or session-mode connection; behind a transaction-mode pooler, set the login role's default with `ALTER ROLE login_user SET role = ...` instead |

Connection fields are passed to `psycopg.connect()`. See the [psycopg documentation](https://www.psycopg.org/psycopg3/docs/api/connections.html) for all available options. SQLBuild always connects in autocommit mode, so `autocommit` fails with `A403`, and it can't connect through an SSH bastion, so `ssh` fails with `A402`. A `role` that doesn't exist fails with `A404` when its lower-case form does, and the error names that role. The target remains authoritative for database and schema qualification.

The user needs `USAGE` on the `plpgsql` language, which PostgreSQL grants to every role by default; if an administrator revoked it, grant it back with `GRANT USAGE ON LANGUAGE plpgsql TO my_user`.

## Shared connections across targets

```toml
adapter = "postgres"

[connections.postgres]
host = "localhost"
user = "my_user"
password = "${ENV:PG_PASSWORD}"
dbname = "analytics"

[targets.prod]
connection = "postgres"
database = "analytics"
schema = "prod"

[targets.dev]
connection = "postgres"
database = "analytics"
schema = "dev"
```

## Functions in unit tests

`sqb test` creates each SQL function the selected tests call in the session's `pg_temp` schema and
calls it as `pg_temp.<name>`, so tests use the current project definition without a build. Temporary
functions belong to one server session: behind a transaction-mode pooler, run `sqb test` through a
direct connection or a session-mode pool, or set `temporary_test_functions = false` so tests call the
built functions. See [Functions in `sqb test`](../testing-reference.md#functions-in-sqb-test).
