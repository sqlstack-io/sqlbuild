<!-- generated-by: sqlbuild skills -->

# Model sinks

> Declare where a model's table is delivered on each target, checked when the project compiles.

Online: https://sqlbuild.com/docs/concepts/models/sinks/

## Contents

- Declaring a sink on a target
- Listing a model's sinks
- Which targets need the sink
- Dynamic models
- What compile checks

A sink delivers a model's table to a destination SQLLoad writes to, such as a ClickHouse database
that serves dashboards. You declare each sink per target in the project file and list the sinks a
model uses in its `MODEL` header; `sqb compile` checks them.

Sinks deliver nothing yet: builds ignore them. Delivery is coming in a later release.

```toml
# sqlbuild_project.toml
[connections.clickhouse_prod]
kind = "clickhouse"
host = "serving.example.com"
user = "loader"
password = "${ENV:CLICKHOUSE_PASSWORD}"

[targets.prod.sinks.serving]
connection = "clickhouse_prod"
loader_schema = "default"

[targets.ci.sinks.serving]
enabled = false
```

```sql
MODEL (
  materialized table,
  sinks ((to serving, table orders_summary, write_strategy replace)),
);

SELECT customer_id, COUNT(*) AS orders FROM __ref("orders") GROUP BY customer_id
```

## Declaring a sink on a target

`[targets.<target>.sinks.<sink>]` takes SQLLoad's target keys, such as `connection`,
`loader_schema` and `naming`. `connection` names a connection SQLLoad signs in to; it can't be a
connection a target, catalog, loader or Recall uses.

`sqlbuild_local.toml` can set or override a target's sink, the same way as other target keys.
Its keys are added to the project file's. Its `enabled`, when it sets one, decides whether the
sink is on; otherwise setting any SQLLoad key there switches the sink on, even when
`sqlbuild_project.toml` sets `enabled = false` for it.

Set `enabled = false`, and no other key, to switch a sink off on a target. A model with that sink
still builds on that target; its table is never delivered there.

## Listing a model's sinks

`sinks` lists one entry per sink. `to` names the sink, `table` names the destination table (the
model's name by default), `targets` and `full_refresh` are SQLBuild's, and every other key is one
of SQLLoad's table and write keys, such as `write_strategy` or `unique_key`:

```sql
MODEL (
  sinks (
    (to serving, table orders_summary, write_strategy replace),
    (to archive, table orders_archive),
  ),
);
```

`full_refresh` says whether the model's full refresh reloads the destination too. It is `true` by
default. Set `full_refresh false` to keep a sink's normal write when its model is rebuilt from
scratch, for example to keep merging into a table other systems also write to:

```sql
MODEL (sinks ((to crm, table orders, write_strategy merge, cursor updated_at, full_refresh false)));
```

## Which targets need the sink

Every target in `sqlbuild_project.toml` or `sqlbuild_local.toml` must configure each sink a model
uses, or switch it off with `enabled = false`. A target that says nothing fails compile:

```text
model 'orders_summary' uses sink 'serving', which target ci doesn't configure; add
[targets.ci.sinks.serving] to sqlbuild_project.toml, or set enabled = false there
```

`targets (...)` narrows an entry to the targets it lists. Only those targets need to configure the
sink; the others need nothing:

```sql
MODEL (sinks ((to serving, table orders_summary, targets (prod))));
```

A listed target must exist and must not switch the sink off.

## Dynamic models

A [dynamic model](dynamic.md) can have a sink only with
`refresh_on_build true`: the warehouse refreshes it on its own schedule otherwise, and there is no
build to deliver after. With `refresh_on_build true`, a build refreshes the model and then delivers
its sinks once delivery is available.

## What compile checks

- Every target a sink delivers on configures it or sets `enabled = false`.
- A sink's `connection` is defined and isn't one of SQLBuild's own connections.
- SQLLoad accepts the sink's target keys and the model's table keys; its message names the setting,
  such as `[targets.prod.sinks.serving] needs a loader_schema`.
- SQLLoad can read the model's warehouse. A sink reads its model through the build's warehouse
  session, which SQLLoad reads on DuckDB, MotherDuck, Snowflake, BigQuery and Databricks; a sink on
  a model in any other warehouse fails compile.
- `enabled = false` comes alone.
- A sink entry's `full_refresh` is `true` or `false`.
- A sink entry's `table` is a table name, and the entry doesn't set `name` or `sql`: the sink
  delivers the model's rows to the table `table` names.
- A dynamic model with a sink sets `refresh_on_build true`.
