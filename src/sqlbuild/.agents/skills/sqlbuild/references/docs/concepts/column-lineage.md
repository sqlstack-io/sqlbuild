<!-- generated-by: sqlbuild skills -->

# Column Lineage

> Trace individual columns through your SQL pipeline offline at compile time.

Online: https://sqlbuild.com/docs/concepts/column-lineage/

SQLBuild traces column- and model-level lineage offline at compile time, with no warehouse
connection. Use it to check impact before changing a column or to trace unexpected values back to
their source:

```bash
sqb lineage daily_revenue.total_revenue_cents
```

```text
Column trace  daily_revenue.total_revenue_cents  upstream

└── stg_payments.amount_cents (aggregation)
    └── raw__payments.amount_cents (direct)
```

Column lineage requires SQL analysis (enabled by default).

## Tracing columns and models

Pass `model.column` to trace a column (`upstream` by default, or `--direction downstream`):

```bash
sqb lineage stg_payments.amount_cents --direction downstream
```

```text
Column trace  stg_payments.amount_cents  downstream

├── daily_revenue.avg_order_value_cents (aggregation)
├── daily_revenue.total_revenue_cents (aggregation)
├── daily_revenue.total_revenue_dollars (aggregation)
├── dim_customers.lifetime_spend_cents (aggregation)
└── fact_orders.payment_amount_cents (direct)
```

Omit the column to trace model dependencies (`upstream`, `downstream`, or `both`):

```bash
sqb lineage fact_orders --direction both
```

See [`sqb lineage`](../cli/lineage.md) for `--depth`, `--format` (`tree`, `list`, `json`), and
`--mode`.

## Transform types and confidence

Each column edge records how the column was derived and how certain the trace is:

| Transform | Meaning | Example |
|-----------|---------|---------|
| `direct` | Passed through unchanged | `SELECT order_id FROM ...` |
| `cast` | Explicitly cast to another type | `SELECT CAST(id AS BIGINT)` |
| `expression` | Used in a computed expression | `SELECT amount * 100 AS amount_cents` |
| `aggregation` | Used inside an aggregate function | `SELECT SUM(amount) AS total` |
| `star` | Included through `SELECT *` | `SELECT * FROM ...` |
| `constant` | Literal value with no upstream column | `SELECT 'active' AS status` |

| Confidence | Meaning |
|------------|---------|
| `high` | Resolved through standard SQL constructs |
| `medium` | Resolved using heuristics |
| `low` | Best-effort across complex or unsupported constructs |

## Analysis modes

| Mode | Default for | Tradeoff |
|------|-------------|----------|
| `fast` | `sqb compile` | Covers common SQL patterns quickly across the whole project |
| `rich` | `sqb lineage` | Deeper resolution through nested CTEs and subqueries |
| `none` | — | Skips column lineage during `sqb compile --lineage-mode none` |

Override either default per invocation:

```bash
sqb compile --lineage-mode rich
sqb lineage fact_orders.payment_amount_cents --mode fast
```

`sqb compile --json` includes per-model lineage counts (`column_count`, `edge_count`, `has_star`);
use `sqb lineage <target> --format json` for the full edge graph. See
[`sqb compile`](../cli/compile.md#column-lineage-modes).

## Limitations

- Requires SQL analysis (`sql_analysis = true`, the default) in a dialect a native parser reads.
  Models in other dialects get no column lineage in either mode, and compile reports `P026` for
  them.
- Deeply nested correlated subqueries, dynamic SQL, and adapter-specific syntax can lower
  confidence.
- `SELECT *` tracks as a `star` edge rather than a per-column mapping when inputs are open.
- Runtime-only columns (such as from dynamic UDFs) are not traced statically.
