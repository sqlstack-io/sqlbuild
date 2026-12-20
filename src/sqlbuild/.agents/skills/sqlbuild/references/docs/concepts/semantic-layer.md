<!-- generated-by: sqlbuild skills -->

# Semantic layer

> Declare a model's dimensions, metrics and time dimension in its MODEL() header, and let SQLBuild check them at compile.

Online: https://sqlbuild.com/docs/concepts/semantic-layer/

## Contents

- The block
- Metrics
- Entities
- Errors
- Details

Declare what a model measures in a `semantic (...)` block in its `MODEL()` header: its dimensions,
its metrics and the time column metrics are aggregated over. `sqb compile` reads the block and
stops on the first mistake, such as an unknown aggregation or two foreign keys to one model that
nobody named.

```sql
MODEL (
  materialized table,
  columns (
    order_id (type INTEGER, key primary),
    customer_id (type INTEGER, references (to __ref("dim_users"), field "user_id")),
    ordered_at (type TIMESTAMP),
    status (type VARCHAR),
    net_amount (type DECIMAL(18, 2)),
  ),
  semantic (
    default_time_dimension ordered_at (granularity day),
    dimensions [status],
    metrics (
      total_revenue (agg sum, expr net_amount, filter "status = 'paid'"),
      order_count (agg count_distinct, expr order_id, filter "status = 'paid'"),
      avg_order_value (expr "total_revenue / order_count"),
      revenue_prior_year (metric total_revenue, time_shift "-1 year"),
    ),
  ),
);
```

## The block

| Key | Value |
| --- | --- |
| `default_time_dimension` | A column, optionally with `(granularity <grain>)` |
| `dimensions` | `[a, b]`, or `(name (expr "...", description "..."), ...)` for dimensions with settings |
| `metrics` | `(name (...), ...)`; see [Metrics](#metrics) |
| `entities` | Names for foreign keys; see [Entities](#entities) |

A granularity is one of `second`, `minute`, `hour`, `day`, `week`, `month`, `quarter` or `year`.

Quote any SQL that is more than one word, such as `expr "date_trunc('month', ordered_at)"` or
`filter "status = 'paid'"`. A column name needs no quotes; a number, `true`, `false` or `null`
does, such as `expr "1"`.

In the `( ... )` form of `dimensions`, give every dimension a setting, such as a `description`. Use
the `[ ... ]` form for plain columns.

## Metrics

A metric is one of three kinds, chosen by the keys it sets:

| Keys | Metric |
| --- | --- |
| `agg`, `expr` | An aggregation of a column or SQL expression. `agg` is `sum`, `count`, `count_distinct`, `avg`, `min` or `max` |
| `expr` | A SQL expression over other metrics, such as a ratio |
| `metric`, `time_shift` | Another metric shifted in time, such as `time_shift "-1 year"` |

Any metric may also set `filter`, a SQL condition on the rows it counts, and `description`.

## Entities

Entities are the keys a model joins through. You don't declare them; each model inherits them
from its [declared keys](models/keys.md):

| Declared | Entity |
| --- | --- |
| `key primary` or `keys (primary [...])` | The model's own entity, named after the model |
| `materialized snapshot` with `unique_key` | The model's own entity, matched in time from `valid_from_column` to `valid_to_column` (default `valid_from` and `valid_to`) |
| `references (...)` or `keys (foreign [...])` | One entity per foreign key, named after the last part of its target's name, such as `dim_users` for `__ref("marts.dim_users")` |

A snapshot's unique key replaces its primary key as the model's own entity.

When a model has two or more foreign keys to the same target, name each one in `entities`:

```sql
MODEL (
  materialized table,
  columns (
    trade_id (type INTEGER, key primary),
    buyer_id (type INTEGER, references (to __ref("dim_users"), field "user_id")),
    seller_id (type INTEGER, references (to __ref("dim_users"), field "user_id")),
    amount (type DECIMAL(18, 2)),
  ),
  semantic (
    entities (
      buyer (column buyer_id),
      seller (column seller_id),
    ),
    metrics (total_volume (agg sum, expr amount)),
  ),
);
```

A composite foreign key is named by all its columns: `ship_to (columns [customer_id, region])`.
SQLBuild never derives a name from a column, such as `buyer` from `buyer_id`.

## Errors

`sqb compile` stops with the model file and the problem:

| Problem | Fix |
| --- | --- |
| An unknown key in the block, a metric or a dimension | Use the keys in the tables above. Metrics are declared directly, with no separate `measures` block |
| An `agg` outside the list | Use `sum`, `count`, `count_distinct`, `avg`, `min` or `max` |
| A metric that is none of the three kinds | Set `agg` and `expr`, `expr` alone, or `metric` and `time_shift` |
| A dimension listed twice | Remove the repeat |
| Two or more foreign keys to one target without names | Name each in `entities` |
| An `entities` name for columns that aren't a foreign key | Declare the foreign key, or fix the column name |
| Two `entities` names for one foreign key | Keep one |
| Two entities with one name, such as a model that references itself | Name the foreign key in `entities` |

## Details

- Changing only a model's `semantic` block doesn't change how the model builds, so it doesn't make
  the model rebuild.
- Column names in the block aren't checked against the model's columns yet.
