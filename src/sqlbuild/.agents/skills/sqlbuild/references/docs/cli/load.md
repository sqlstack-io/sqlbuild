<!-- generated-by: sqlbuild skills -->

# sqb load

> Run loads and loaders into the warehouse.

Online: https://sqlbuild.com/docs/cli/load/

## Contents

- Usage
- Flags
- Examples
- Selection
- Execution order
- Output
- Auto-load during builds

Runs the [loads](../concepts/sources.md#loads) and [loaders](../concepts/python-nodes/loaders.md)
you select, and nothing else. `sqb load` is a `sqb build` of just the loading nodes the selectors
reach: loads, loaders and the sources they fill. It compiles and plans the project as `sqb build`
does, loads in the same order and the same way, and runs no models, unit tests or audits.

## Usage

```bash
sqb --project-dir <path> load [flags]
```

## Flags

| Flag | Description |
|------|-------------|
| `--select`, `-s` | [Selectors](../concepts/selectors.md), as for `sqb build`; only the loads, loaders and sources they select run |
| `--exclude` | Selectors to leave out |
| `--reload` | Reload managed sources from scratch: each table is rebuilt from what its loader returns, with `ctx.is_reload` `True` and `ctx.cursor_value` `None` |
| `--concurrency` | Number of worker connections (default: from settings or 1) |
| `--start-cursor` | Where loaders' cursor windows start, included, as `ctx.cursor_value`: a date, an ISO timestamp or an integer, in the [cursor column's type](../concepts/python-nodes/loaders.md#loading-a-chosen-window). Every selected loader needs a `cursor_column`; otherwise the run fails before loading, naming the loader |
| `--end-cursor` | Where they end, given the same way as `--start-cursor`. A date includes that whole day, so `ctx.cursor_end` is the next day; an integer is included, so `ctx.cursor_end` is one more; a timestamp is `ctx.cursor_end` itself and is not included |
| `--start-cursor-ts`, `--end-cursor-ts` | The window's bounds as ISO timestamps |
| `--start-cursor-int`, `--end-cursor-int` | The window's bounds as integers |
| `--json` | Output results as JSON |
| `--json-output` | Write JSON results to a file path |
| `--vars` | Override project variables with a JSON object (`--vars '{"key": "value"}'`) or `KEY=VALUE`; repeatable ([Project variables](../concepts/interpolation.md#project-variables)) |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `build_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |
| `--no-inherit` | Select a past run's nodes without [starting from its settings](../concepts/selectors.md#starting-from-the-runs-settings) |

## Examples

```bash
# Run every load and loader
sqb load

# Load one source: its loader runs, reading any intermediate loader's existing table
sqb load --select raw_customers

# Load one source with the intermediate loaders it depends on
sqb load --select +raw_customers

# Run an intermediate loader and the sources downstream of it
sqb load --select fetch_events+

# Run one load
sqb load --select load:shop

# Reload all sources (full refresh behavior)
sqb load --reload

# Load one week, 1 to 7 May, of a loader with a DATE cursor
sqb load --select raw_daily_sales --start-cursor 2026-05-01 --end-cursor 2026-05-07
```

## Selection

Selectors mean what they mean for `sqb build`, narrowed to loading nodes:

- A bare name selects only that node. A source whose loader depends on an intermediate loader
  reads that loader's existing table; if the table doesn't exist yet, the load stops with `S000`
  and suggests `+source:<name>`. Excluding an intermediate loader the selection needs does the
  same.
- `+name` adds the loaders and assets upstream of it, and `name+` the loaders, loads and sources
  downstream of it.
- An unknown name fails with `S007`. A selection that reaches nothing that loads succeeds with
  nothing to do, and a project without any load or `@loader` prints a note and exits.

## Execution order

Loads, loaders and sources run in dependency order, as in `sqb build`: an intermediate loader before
the sources whose loaders depend on it.

## Output

The output is the build's: the plan, then each loading node as it runs, then the summary.

```text
Plan ready  2 sources to load, 1 load to load

Loaders to load (1)
└── fetch_events         table

Sources to load (1)
└── raw_events           table

Execution  sqb load  (concurrency: 1)

  1/3  loader    fetch_events         OK     0.04s  rows=2
  2/3  source    raw_events           OK     0.04s  rows=2
  3/3  load      shop                 OK     0.19s  rows=4

✓ Completed successfully  PASS=3  WARN=0  FAIL=0  SKIP=0  TOTAL=3  (0.78s)
```

`--json` writes the build's result document with `"command": "load"`; each load, loader and source
is an entry under `assets`.

## Auto-load during builds

`sqb build` automatically loads managed sources before building dependent models. This is controlled by the `auto_load_sources` setting (default: `true`) and the `--load` / `--no-load` / `--reload` flags:

```bash
# Default: auto-load is on
sqb build

# Explicitly skip loading
sqb build --no-load

# Force reload
sqb build --reload
```

With loading off, through `--no-load` or `auto_load_sources = false`, no loader runs, even for a
source selected by name such as `sqb build --no-load --select raw_orders`. Managed sources in the
selection stay in the plan, and their audits check the data they already hold, at the end of the
build if no model reads them. A source outside the selection is neither loaded nor audited.

See [Loaders](../concepts/python-nodes/loaders.md) for full documentation on write strategies, the loader context API, and source deferral.
