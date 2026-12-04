<!-- generated-by: sqlbuild skills -->

# sqb debug

> Validate project configuration and test the warehouse connection.

Online: https://sqlbuild.com/docs/cli/debug/

Checks that your project config is valid, the adapter is resolvable, and the warehouse connection works. Useful for diagnosing setup issues. It reads only the configuration, the adapter and the providers, so an error in a model,
macro or Python node does not stop it.

For detailed progress from any other command, use the global [`--debug`](build.md#global-options) option instead, as in `sqb --debug build`.

## Usage

```bash
sqb debug [flags]
```

## What it checks

The command reports four groups of checks:

**Runtime** - SQLBuild version, Python version, Python path, OS info.

**Configuration** - Finds and validates `sqlbuild_project.toml`, loads `sqlbuild_local.toml` if present, shows the [env file](../concepts/project-configuration.md#env-file) and how many variables came from it, resolves the adapter, active target, connection, database, and schema. For Snowflake it also shows the warehouse each [command group](../concepts/adapters/snowflake.md#command-group-warehouses) connects with and where that value came from. Each job with a `warehouse` that may run on the selected target gets a `job <name> warehouse` row: the warehouse its name means there, an error for a name the target doesn't define, or `not applied` when the adapter has no warehouse. `--warehouse` omits them.

**Providers** - Counts the [providers](../concepts/python-nodes/providers.md) whose [secrets](../concepts/python-nodes/providers.md#secrets) are all set, and lists each missing secret as `WARN`. When every secret is set it prints one line. `--verbose` lists every provider and secret, and marks a secret the env file set as `set from env file`. Values are never shown.

```text
Providers:
  providers: 2 of 3 ready [WARN missing secrets]
  slack_alerts: SLACK_WEBHOOK_URL [WARN missing]
  more: sqb debug --verbose lists every provider [SKIP]
```

**Connection** - Displays connection settings as `sqb debug` itself uses them, with the target's `query_warehouse` applied (secrets are masked), attempts to connect to the warehouse, and runs `SELECT 1` to verify query execution.

## Flags

| Flag | Description |
|------|-------------|
| `--no-connection` | Skip the connection and query tests. Useful for validating config without warehouse access. |
| `--json` | Output results as JSON instead of formatted text, with `missing_secrets` counting the unset provider secrets and `history_reads_wake_compute` saying whether reading warehouse history starts billed compute. |
| `--verbose` | List every provider and secret setting, set or missing. |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `query_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |

## Example

```bash
sqb debug
```

```
SQLBuild Diagnostics

Runtime:
  sqlbuild version: 0.134.8
  python version: 3.14.3
  python path: /home/user/.venv/bin/python3
  os info: Linux-6.6.87

Configuration:
  project file: /home/user/waffle_shop/sqlbuild_project.toml [OK found and valid]
  local config: /home/user/waffle_shop/sqlbuild_local.toml [OK found]
  env file: /home/user/waffle_shop/.env [OK loaded, 3 variables]
  project: waffle_shop [OK loaded]
  adapter: snowflake [OK found]
  target: dev [OK resolved]
  connection: snowflake_dev [OK resolved]
  database: ANALYTICS [OK resolved]
  schema: DEV [OK resolved]
  build warehouse: BUILD_WH [OK sqlbuild_project.toml [targets.dev] build_warehouse = "build"]
  query warehouse: TRANSFORM_WH [OK connection warehouse]
  sync warehouse: TRANSFORM_WH [OK connection warehouse]
  job nightly_orders warehouse: LARGE_WH [OK job nightly_orders warehouse = "large"]

Providers:
  providers: none discovered [OK none discovered]

Connection:
  account: myorg-myaccount
  authenticator: programmatic_access_token
  database: ANALYTICS
  role: TRANSFORMER
  schema: DEV
  token: ****
  user: SQLBUILD_USER
  warehouse: TRANSFORM_WH
  connection test: [OK connected]
  query test: [OK SELECT 1]
```

## Exit codes

Returns `0` when all checks pass, `1` when any check fails (e.g. connection refused, invalid config). A missing provider secret is a warning and doesn't fail the command.
A failed run is recorded in [Recall](../concepts/observability/recall.md) with the first failed
check as its cause:

| `error_code` | `error_type` | Meaning |
|------|------|---------|
| `C980` | `ConnectionError` | The connection test failed |
| `C981` | `QueryError` | The connection worked but `SELECT 1` failed |
| `C982` | `ConfigurationError` | Another check failed, such as an invalid configuration file |
