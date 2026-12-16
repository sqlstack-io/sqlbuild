<!-- generated-by: sqlbuild skills -->

# sqb freshness

> Observe source freshness without writing state.

Online: https://sqlbuild.com/docs/cli/freshness/

## Contents

- Usage
- Flags
- Source selection
- Observation without state
- Comparing against state
- CI integration
- JSON output
- See also

Observes the current data version of each source and reports whether the data has changed since the last build. Does not write any state or trigger builds.

## Usage

```bash
sqb freshness [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select`, and both forms can be combined. `--project-dir <path>`, `--no-color`, and `--debug` can go before or after the command name.

## Flags

| Flag | Description |
|------|-------------|
| `--state` | Compare observations against stored freshness state from the last build |
| `--fail-on-error` | Exit with code 1 if any source observation fails or is unknown |
| `--fail-on-stale` | Exit with code 1 if any source has changed, is unknown, or errored (requires `--state`) |
| `--json` | Print the JSON report to stdout; the human-readable results go to stderr |
| `--json-output` | Write the JSON report to a file path; the results still print to stdout, or to stderr with `--json` |
| `--no-sql-analysis` | Disable compile-time SQL analysis (`--no-sql-validation` is an alias) |
| `SELECTOR ...` | Positional selectors, the same as `--select` |
| `--select`, `-s` | Select specific sources or models (sources upstream of selected models are included) |
| `--exclude` | Exclude specific sources or models |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `query_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |
| `--no-inherit` | Select a past run's nodes without [starting from its settings](../concepts/selectors.md#starting-from-the-runs-settings) |

## Source selection

Without `--select`, all sources in the project are observed. When `--select` is provided, selectors work like other commands: you can select sources by name, or select models and their upstream sources are automatically included:

```bash
# Observe all sources
sqb freshness

# Observe a specific source
sqb freshness raw_orders

# Observe sources upstream of a model
sqb freshness fact_orders
```

## Observation without state

By default, `sqb freshness` observes the current data version of each source and reports what it found. No comparison is made against previous observations:

```bash
sqb freshness
```

```
Source freshness

Observed (3)
├── raw_customers  value 2026-06-05T14:30:00+00:00  kind timestamp  via column
├── raw_orders     value 2026-06-05T12:00:00+00:00  kind timestamp  via column  tolerance 15m
└── raw_payments   value 2026-06-05T14:28:00+00:00  kind timestamp  via column  tolerance 15m

OBSERVED=3  CHANGED=0  UNCHANGED=0  TOLERATED=0  UNKNOWN=0  ERROR=0
```

Sources without explicit `freshness:` config are auto-observed using the `adapter` strategy if the adapter supports table metadata. Sources that can't be observed (expression sources, managed sources without freshness config on unsupported adapters) show as `unknown`.

Each source is reported on its own. Adapter metadata is fetched in one batched lookup, but a
source the metadata can't describe affects only that source: it shows as `unknown` with the
reason (for example a view, an external table, a table with no last-modified time, or a table the
metadata lookup did not find). A column or SQL freshness query that fails shows as `error`. The
other sources are still observed.

## Comparing against state

Use `--state` to compare current observations against the freshness state stored from the last successful build:

```bash
sqb freshness --state
```

```
Source freshness

Changed (1)
└── raw_orders     previous 2026-06-05T12:00:00+00:00  current 2026-06-05T15:45:00+00:00  tolerance 15m

Unchanged (1)
└── raw_customers  previous 2026-06-05T14:30:00+00:00  current 2026-06-05T14:30:00+00:00

Tolerated (1)
└── raw_payments   previous 2026-06-05T14:28:00+00:00  current 2026-06-05T14:30:00+00:00  tolerance 15m

OBSERVED=0  CHANGED=1  UNCHANGED=1  TOLERATED=1  UNKNOWN=0  ERROR=0
```

### Statuses

| Status | Meaning |
|--------|---------|
| `observed` | Successfully observed (no state comparison) |
| `changed` | Data version differs from the stored state |
| `unchanged` | Data version matches the stored state exactly |
| `tolerated` | Data version differs but is within the `lag_tolerance` threshold |
| `unknown` | No freshness config and adapter metadata unavailable, metadata unavailable for an existing table, or no previous state to compare against |
| `error` | Observation failed (e.g. source table does not exist, query error) |

## CI integration

Use `--fail-on-error` to fail the pipeline if any source can't be observed:

```bash
sqb freshness --fail-on-error
```

Use `--fail-on-stale` with `--state` to fail if any source has new data that hasn't been built yet:

```bash
sqb freshness --state --fail-on-stale
```

This is useful for CI gates that should block if source data has changed but the pipeline hasn't run yet.

## JSON output

```bash
sqb freshness --json
```

```json
{
  "sources": [
    {
      "name": "raw_orders",
      "status": "observed",
      "strategy": "column",
      "value_kind": "timestamp",
      "current_data_version": "2026-06-05T15:45:00+00:00",
      "previous_data_version": null,
      "lag_tolerance": "15m",
      "target": {
        "database": null,
        "schema": "raw",
        "name": "orders"
      },
      "message": null,
      "age_status": null
    }
  ],
  "summary": {
    "observed": 1,
    "changed": 0,
    "unchanged": 0,
    "tolerated": 0,
    "unknown": 0,
    "errors": 0,
    "age_pass": 0,
    "age_warn": 0,
    "age_error": 0,
    "age_unknown": 0
  }
}
```

## See also

- [Sources: Source freshness](../concepts/sources.md#source-freshness) for freshness configuration
- [Planning and Change Detection](../concepts/planning.md) for how freshness feeds into change-aware builds
