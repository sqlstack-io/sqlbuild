<!-- generated-by: sqlbuild skills -->

# sqb plan

> Preview what SQLBuild will do before executing.

Online: https://sqlbuild.com/docs/cli/plan/

## Contents

- Usage
- Flags
- Output
- Timings
- Exit codes and planning errors
- Missing upstream dependencies

Previews the execution plan—change detection, backfill actions, migrations, loads, and selector
scope—without modifying the warehouse.

## Usage

```bash
sqb plan [SELECTOR ...] [flags]
```

Positional `SELECTOR` arguments work like `--select`.

## Flags

| Flag | Description |
| --- | --- |
| `SELECTOR ...`, `--select`, `-s`, `--exclude` | Select or exclude resources |
| `--as <target>` | Compile and plan for another target through the active connection (read-only) |
| `--defer-to <target>` | Resolve unselected references against another target |
| `--plan-from live\|synced_state` | Override target's [`plan_from`](../concepts/project-configuration.md#planning-from-synced-state) |
| `--changed[=definition,source_data]`, `--reach job\|all` | Preview [`sqb build --changed`](build.md#building-only-what-changed) (`changed` object in `--json`) |
| `--full-refresh` | Plan a full rebuild for selected models (unless `full_refresh false`) |
| `--allow-type-change-rebuild` | Plan the table rewrite a load needs for a column type change, as [`sqb build`](build.md#flags) runs it |
| `--start-cursor`, `--end-cursor`, `--start-cursor-ts`, `--end-cursor-ts`, `--start-cursor-int`, `--end-cursor-int` | Cursor window overrides (fails `S303` on mixed cursor types) |
| `--no-python`, `--no-sql-analysis`, `--no-cache`, `--no-job-settings` | Exclude read-side Python assets, skip SQL analysis, bypass cache, or ignore job settings |
| `--discover` | Run `@discover` functions live for this plan ([Discovered nodes](../concepts/python-nodes/discovered-nodes.md)) |
| `--ignore-audit-failures`, `--no-ignore-audit-failures` | Preview audit-failure handling ([Ignoring audit failures](../concepts/audits.md#ignoring-audit-failures)) |
| `--selection-diagnostics` | Warn on unselected changed upstreams ([Selection and staleness](../concepts/planning/selection-and-staleness.md)) |
| `--timings` | Print per-step planning durations ([Timings](#timings)) |
| `--json` | Emit structured JSON plan |
| `--server`, `--location-id`, `--ca-cert` | Resolve [`run:` / `failed:` / `skipped:`](../concepts/selectors.md#selecting-from-a-past-run) selectors against a server |
| `--no-inherit` | Select a past run's nodes without [starting from its settings](../concepts/selectors.md#starting-from-the-runs-settings) |
| `--warehouse <name>` | Name of a warehouse of the selected target to run on; overrides the target's `build_warehouse` and the connection warehouse ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)) |

## Output

```text
Plan ready  15 selected, 2 sources to load

Sources to load (2)
├── raw__customers                     table
└── raw__orders                        delete_insert (cursor: ordered_at)

First run (12)
├── stg_orders                         view
├── fact_orders                        table
├── hourly_order_activity              delete_insert (timestamp, microbatch)
│   ├── cursor  activity_hour (timestamp)
│   └── mode  microbatch
...
Seeds (1)
└── waffle_types  (first_run)

✓ Plan complete  15 selected, 2 sources to load
```

- **Changes and migrations:** Lists `Migrations`, `Column migrations` (with rename hints when
  removed/added columns look similar), `Loads to load` (fails `S304` if a load misses a selected
  table), `Function changed`, and each model's replay decision
  ([Replay decisions](../concepts/planning/replay-decisions.md)). Warnings appear before the final
  completion line.
- **JSON (`--json`):** Includes per-model `reason` (`function_changed`, `renamed`,
  `planning_error`, etc.), `query_diff`, `config_diff`, `schema_findings`, `migrations`, `loads`,
  `audits_not_run`, `audit_gates`, and `cant_run`.
- **Audit gates:** Lists each `error` singular audit over several relations with the models it holds
  back until it passes, such as `orders_have_customers  gates customer_ltv, ltv_report`
  ([Singular audits](../concepts/audits.md#singular-audits)). An audit whose failures are ignored
  gates nothing.
- **Warehouses:** Names the warehouse of each named job and each model with its own `warehouse`,
  such as `Nodes of job nightly_orders run on warehouse LARGE_WH (large)` and
  `Model orders runs on warehouse LARGE_WH (large)`. `--json` maps each job under `job_warehouses`,
  and each model under `model_warehouses`, to its `name` and `warehouse`. When the adapter has no
  warehouse, `warehouse` is `null` and `not_applied` gives the reason
  ([Command-group warehouses](../concepts/adapters/snowflake.md#command-group-warehouses)).
- **Missing provider secrets:** Lists blocked providers, unset variables, affected nodes, and
  readers under **Can't run** (`cant_run` in `--json`; see
  [Secrets](../concepts/python-nodes/providers.md#plans-and-runs)).

## Timings

`--timings` prints wall time and share for each planning stage (discovery, compile, rules,
warehouse connection, reading warehouse state, change detection, source freshness, plan assembly,
and writing the plan).

## Exit codes and planning errors

`sqb plan` exits `0` when the plan succeeds (including warnings) and `1` when any error would block
`sqb build` (such as `M114` name claims, `S203` `full_refresh false` violations, `S302` cursor
errors, or compile/source errors), or when SQLLoad's plan of a `load:` lists Errors, such as an
in-place route Snowflake can't take.

Per-model planning errors do not abort planning for other models—they appear under **Planning
failed** (`"action": "error"`, `"reason": "planning_error"` in `--json`) while `sqb build` refuses
to run any selection containing them. Pre-plan errors under `--json` print `{"error": {"code",
"message", "help"}}` to stdout and exit `1`.

## Missing upstream dependencies

Planning a partial selection whose upstream models, seeds, or audit-read relations do not exist in
the target fails with `S301` and prints concrete remediation options:

```text
error[S301]: 3 upstream models and seeds this build reads don't exist in target 'dev'
  stg_orders
  stg_payments
  waffle_types

  If they exist in prod:
    read them from it for this run:  --defer-to prod
    copy them into this target:      sqb clone --from prod -s stg_orders stg_payments waffle_types
  Or build them too:                 add + before your selection
```

| Fix | When to use |
| --- | --- |
| `--defer-to <origin>` | Read missing resources from another target for this run |
| `sqb clone --from <origin> -s ...` | Copy missing resources into this target (suggested when clone policies allow) |
| `+` prefix (`+fact_orders`) | Build the upstream chain together (note: does not pull in non-lineage audit reads—select or build those separately) |

Explicitly selected singular audits whose references do not exist also fail with `S301`; implicitly
included singular audits are listed under `Audits not run` (`audits_not_run` in `--json`) and
skipped without failing the build. Missing external source tables fail with `S405`
([Missing source tables](../concepts/planning/source-freshness.md#missing-source-tables)).
