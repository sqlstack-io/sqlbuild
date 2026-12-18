<!-- generated-by: sqlbuild skills -->

# sqb lineage

> Explore model and column-level dependency graphs from the command line.

Online: https://sqlbuild.com/docs/cli/lineage/

## Contents

- Usage
- Flags
- Model lineage
- Column lineage
- Job group lineage
- Examples

Inspect upstream and downstream dependencies for models, sources, seeds, functions, or individual
columns as a tree, edge list, or JSON—fully offline. See [Column Lineage](../concepts/column-lineage.md)
for transform types, confidence levels, and analysis modes.

## Usage

```bash
sqb lineage <target> [flags]              # model/resource dependency graph
sqb lineage <model>.<column> [flags]      # column lineage trace
sqb lineage --select <selector> [flags]   # lineage for a selector scope
sqb lineage job_group:<group> [flags]     # what each member of a job group waits for
sqb lineage job:<member> --within job_group:<group>
```

Provide either a positional target or `--select`.

## Flags

| Flag | Description |
| --- | --- |
| `--direction upstream\|downstream\|both` | Traversal direction (default `upstream`; `both` is model lineage only) |
| `--depth N\|all` | Max hops from focus node(s) (default `all`) |
| `--format tree\|list\|json`, `--json` | Output format (default `tree`) |
| `--mode rich\|fast` | Column lineage mode (default `rich`) |
| `--within job_group:<group>` | With a `job:<member>` target, show that member of the group alone |
| `--select`, `-s`, `--exclude` | Select/exclude scope (same syntax as `compile`/`plan`/`build`) |
| `--no-sql-analysis` | Disable compile-time SQL analysis (`--no-sql-validation` alias) |
| `--allow-missing-secrets` | Run without provider secrets ([Secrets](../concepts/python-nodes/providers.md#secrets)) |

In selector mode without `--direction`, `--depth` works with name, glob, source, seed, and
path-between selectors (not `tag:`, `path:`, or comma-intersection selectors).

## Model lineage

```bash
sqb lineage fact_orders --direction both
```

```
Lineage  model  fact_orders  sql/models/marts/fact_orders.sql  both
upstream
├── model  stg_orders  models/staging/stg_orders.sql
│   └── source  raw__orders  sources/raw.yml
├── seed  waffle_types  seeds/waffle_types.csv
└── udf  udf__is_completed_order
downstream
├── model  daily_revenue  models/marts/daily_revenue.sql
└── table_fn  table_fn__customer_orders
```

Repeated nodes are marked `(already shown)`. `--format list` prints directed `from -> to` edges;
`--json` outputs `nodes`, `edges`, `focus`, and `direction`.

## Column lineage

```bash
sqb lineage fact_orders.total_cents
```

```
Column trace  fact_orders.total_cents  upstream

└── stg_payments.amount_cents (expression)
    └── raw__payments.amount_cents (direct)
```

Each edge includes a transform type (`direct`, `expression`, `aggregation`, `cast`, `star`,
`constant`) and confidence level. `--json` outputs `target`, `direction`, `metadata`, and `trace`.

## Job group lineage

`sqb lineage job_group:<group>` lists each member of a [job group](../concepts/orchestration/job-groups.md)
in run order: the members it waits for, with the nodes that link them, the members it waits for only
through those, and the members waiting for it. A member that reads another without waiting for it
(`wait_for = { exclude }`) is listed apart.

```bash
sqb lineage job_group:nightly_job_group
```

```
load_job  in nightly_job_group
  feeds
    staging_job   via raw_orders

lookups_job  in nightly_job_group
  waits for no other member, and none waits for it

staging_job  in nightly_job_group
  waits for
    load_job   via raw_orders
  feeds
    marts_job   via stg_orders

marts_job  in nightly_job_group
  waits for
    staging_job   via stg_orders
  indirectly waits for
    load_job   through staging_job
  doesn't wait for (wait_for exclude)
    lookups_job   via regions
```

A link through nodes no member builds names the path, such as
`via shop_orders → shop.orders → stg_orders`. `--within` shows one member, and `--json` prints
`group` and `members`, each with `waits_for`, `indirectly_waits_for`, `feeds` and `not_waited_for`.
`job:<group>` is refused with the `job_group:` form to use instead.

## Examples

```bash
sqb lineage fact_orders --direction both --depth 1
sqb lineage fact_orders.order_id --direction downstream
sqb lineage --select "stg_orders~daily_activity_rollup"
sqb lineage fact_orders --json
```
