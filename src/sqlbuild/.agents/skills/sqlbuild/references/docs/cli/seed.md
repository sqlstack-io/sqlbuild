<!-- generated-by: sqlbuild skills -->

# sqb seed

> Load seed CSV files into the warehouse.

Online: https://sqlbuild.com/docs/cli/seed/

Loads seed CSV files into the warehouse as tables. Seeds are fully replaced on every run, without
running their audits; `sqb build` audits seeds before replacing them.

## Usage

```bash
sqb seed [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select`, and both forms can be combined. `--project-dir <path>`, `--no-color`, and `--debug` can go before or after the command name.

## Flags

| Flag | Description |
|------|-------------|
| `SELECTOR ...` | Positional selectors, the same as `--select` |
| `--select`, `-s` | Select specific seeds by name |
| `--exclude` | Exclude specific seeds |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `build_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |
| `--no-inherit` | Select a past run's nodes without [starting from its settings](../concepts/selectors.md#starting-from-the-runs-settings) |

## Examples

```bash
# Load all seeds
sqb seed

# Load a specific seed
sqb seed seed:waffle_types
```
