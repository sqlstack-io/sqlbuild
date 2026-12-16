<!-- generated-by: sqlbuild skills -->

# sqb check

> Run Python checks against assets and loaders.

Online: https://sqlbuild.com/docs/cli/check/

Runs Python [checks](../concepts/python-nodes/checks.md) in isolation. Checks validate the output of assets and loaders. For SQL relation validation, use [`sqb audit`](audit.md) instead.

## Usage

```bash
sqb check [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select`, and both forms can be combined. `--project-dir <path>`, `--no-color`, and `--debug` can go before or after the command name.

## Flags

| Flag | Description |
|------|-------------|
| `SELECTOR ...` | Positional selectors, the same as `--select` |
| `--select`, `-s` | Select checks to run (by name, `check:`, `tag:`, or the checks a past run's `run:`, `failed:` or `skipped:` names); graph operators such as `+` are rejected with `C681` |
| `--exclude` | Exclude checks from the selection |
| `--server`, `--location-id`, `--ca-cert` | Read the runs that [`run:`, `failed:` and `skipped:`](../concepts/selectors.md#selecting-from-a-past-run) name from this server's runs of the location, with your [`sqb login`](login.md) session, instead of the local Recall history |
| `--no-sql-analysis` | Disable compile-time SQL analysis (`--no-sql-validation` is an alias) |
| `--json` | Print check results as JSON |
| `--json-output` | Write check results JSON to a file path |
| `--vars` | Override project variables with a JSON object or `KEY=VALUE`; repeatable ([Project variables](../concepts/interpolation.md#project-variables)) |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `build_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |

Selecting a non-check node is rejected; use [`sqb build`](build.md) to run assets. `audit:` is rejected with `C682`; use [`sqb audit`](audit.md) to run audits.

## Examples

```bash
# Run all checks
sqb check

# Run one check
sqb check check_orders_exported

# Run checks by tag
sqb check tag:exports

# Rerun the checks that failed in a past run
sqb check failed:20261125T1426

# Print results as JSON
sqb check --json
```

## Output

Checks report PASS, FAIL, or WARN per check. A failing `error`-severity check exits non-zero; `warn`-severity failures are reported without failing the command.

Results are written to `target/run/checks/python_checks.json`.

## Relationship to build

`sqb build` runs relevant Python checks by default after the assets, loaders, models, sources, and seeds they depend on have run. `sqb build --no-audits` skips checks alongside audits. `sqb check` runs only checks, on demand.
