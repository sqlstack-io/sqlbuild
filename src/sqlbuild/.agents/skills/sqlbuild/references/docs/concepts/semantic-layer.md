<!-- generated-by: sqlbuild skills -->

# Semantic layer

> Declare a model's dimensions, metrics and time dimension in its MODEL() header, and let SQLBuild check them at compile.

Online: https://sqlbuild.com/docs/concepts/semantic-layer/

## Contents

- The block
- Metrics
- Entities
- Semantic files
- Exports
- Compiled output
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

## Semantic files

Metrics that combine several models, and curated views, live in TOML files below `semantic/`. A
model's own dimensions and metrics stay in its header, so a semantic file can't declare
`[semantic_model.*]`.

```toml
# semantic/metrics.toml
[metric.revenue_per_user]
expr = "total_revenue / user_count"

[metric.revenue_all_countries]
metric = "total_revenue"
grain = { exclude = ["dim_users__country"] }
filter = { drop = ["dim_users__country"] }
hidden = true

# semantic/views/finance.toml
[semantic_view.finance]
metrics = ["total_revenue", "revenue_per_user"]
dimensions = ["fct_orders__status", "dim_users__country", "metric_time"]
default_filters = ["fct_orders__status <> 'refunded'"]
rls = ["dim_users__country = @@CTX:country"]
```

A filter names a dimension as `<entity>__<dimension>`. Semantic files aren't templated, so `{{ }}`
or `{% %}` stops the compile. Write a value instead as `@@name`, `@@ENV:NAME`,
`@enum("name").MEMBER` or `@const("name")`, and the querying caller's value as `@@CTX:key`. A
query binds a value written this way as a typed literal; it is never spliced into the SQL. Filters
in a model's header apply only to that model.

| Table | Keys |
| --- | --- |
| `[metric.<name>]` | `agg`, `expr`, `metric`, `filter`, `grain`, `time_shift`, `percentile`, `discrete`, `approximate`, `time_dimension`, `non_additive`, `label`, `description`, `hidden` |
| `[semantic_view.<name>]` | `metrics`, `dimensions`, `default_filters`, `rls`, `export`, `label`, `description` |

`grain` is `{ keep_only = [...] }`, `{ exclude = [...] }` or `{ include = [...], agg = "..." }`. A
stage `filter` is `{ drop = [...] }`, `{ replace = [...] }` or `{ extend = [...] }`, with `extend`
allowed beside either; a metric that sets `agg` takes only row conditions. Each metric and view
name is declared once across all semantic files.

If `semantic/` already belongs to another tool, list it in `extra_paths` and SQLBuild doesn't read
it.

Name the project's time spine, the model of one row per period that time queries join to fill
periods without rows, in `sqlbuild_project.toml`:

```toml
[semantic]
time_spine = { model = "dim_dates", column = "date_day", granularity = "day" }
```

`granularity` is `second`, `minute`, `hour`, `day`, `week`, `month`, `quarter` or `year`.

## Exports

A semantic view with `export` is built by `sqb build` as a table or view that BI tools query
without a semantic layer server:

```toml
# semantic/views/sales.toml
[semantic_view.country_revenue]
metrics = ["total_revenue", "order_count"]
dimensions = ["dim_users__country"]
export = { materialized = "table", schema = "bi" }
```

SQLMetric writes the view's query, every metric by every dimension after its default filters, and
SQLBuild builds it as a model named after the view. It depends on the models and time spine the
view reads, so a build rebuilds it when they or the view's metrics change, with the same write
claims, lineage and job groups as any model. `materialized` is `table` or `view`, and `schema` is
the model's schema, which the target keeps when it sets `schema = "preserve"` or a per-model
template; a target with one schema builds the export there.

Each export carries the tag `sqlmetric_export`, so `sqb build --select tag:sqlmetric_export`
builds them alone, and build output shows them as `(from metric view)`. A
[job](orchestration/jobs.md) can select the tag too. In a
[job group](orchestration/job-groups.md), the member that builds the exports waits for
the members that build what they read and, by default, skips an export whose inputs failed; see
[failure handling](orchestration/job-groups.md#failure-handling).

`sqb compile` stops when:

- the project's adapter isn't `duckdb` or `motherduck`, which SQLMetric writes exports for;
- the view filters rows per caller with `rls` or `@@CTX`, which a built relation can't;
- a model already has the view's name: rename the view or the model;
- the view's name or schema isn't letters, digits and underscores;
- the time spine isn't a model or seed;
- SQLMetric reports an error in any metric or view, since it plans exports over the whole layer.

`sqb refactor` and `sqb contract write` leave exports alone: change the semantic view instead.

## Compiled output

`sqb compile --manifest` writes `target/semantic.json` beside `target/manifest.json` when the
project declares a semantic block, a semantic file or a time spine. A semantic layer tool reads it
without parsing SQL:

```json
{
  "semantic_version": 1,
  "time_spine": { "relation": "main.dim_dates", "column": "date_day", "granularity": "day" },
  "documents": [
    { "path": "sql/models/fct_orders.sql", "semantic_model": { "fct_orders": { "relation": "main.fct_orders", "...": "..." } } },
    { "path": "semantic/metrics.toml", "metric": { "revenue_per_user": { "expr": "total_revenue / user_count" } } }
  ]
}
```

Each document is one file: a model header as a `semantic_model` with its built relation, declared
column types, entities, dimensions and metrics, or a semantic file's tables as written. Models come
first in path order, then semantic files. Readers check `semantic_version` first.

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
| `[semantic_model.*]` in a semantic file (`D013`) | Move the model's dimensions and metrics into its header |
| `{{ }}` or `{% %}` in a semantic file (`D013`) | Write the value with an `@` form |
| An empty or blank filter, or a stage filter on an `agg` metric (`D013`) | Write the conditions, or move the stage filter to a metric that sets `metric` |
| A metric or view name in two semantic files (`D013`) | Keep one definition |
| A metric that names a metric no model or semantic file declares (`D013`) | Fix the name, or write another model's metric as `<model>.<metric>` |
| A dimension, or a metric's column, that the model's `columns` don't declare (`D013`) | Declare the column, or give the dimension or metric an `expr` |
| A dimension path whose entities reach no model that declares it (`D013`) | Write it as `<entity>__<dimension>`, through entities joined in order |
| A view or semantic file metric dimension or filter that a model of its metrics can't reach through its foreign keys, in order (`D013`) | Add the foreign key, or read the dimension only with metrics whose models reach it |
| One entity name that keys two models which both declare the dimension (`D013`) | Name the foreign keys to each model differently in `entities` |
| A header metric filter naming a column the header's `columns` don't declare (`D013`) | Declare the column, or fix the name |
| `sum` or `avg` of a column declared as text, a date or a time (`D013`) | Aggregate a numeric column, or use `count` |
| A time spine model or column the project doesn't declare (`D013`) | Name the model of one row per period and its column |

## Details

- Changing only a model's `semantic` block doesn't change how the model builds, so it doesn't make
  the model rebuild.
- Column names are checked only for models whose header declares `columns` and binds no
  `model_schema`. A dimension or metric with an `expr` isn't checked beyond the metric names it
  reads.
- When a model binds a `model_schema` and its `keys` name the schema's columns, `sqb compile`
  skips these reference checks and prints a note naming the model.
- In a model header, a bare metric name means that model's own metric; name another model's as
  `<model>.<metric>`. Metric, entity and dimension names are case-sensitive.
