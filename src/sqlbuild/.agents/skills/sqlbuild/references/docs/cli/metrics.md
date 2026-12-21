<!-- generated-by: sqlbuild skills -->

# sqb metrics

> List the project's metrics, compile metric queries to SQL and answer them with SQLMetric.

Online: https://sqlbuild.com/docs/cli/metrics/

`sqb metrics` reads the project's [semantic layer](../concepts/semantic-layer.md) with
[SQLMetric](https://github.com/sqlstack-io/sqlmetric). It compiles the project in memory, so it
sees the same relations `sqb compile --manifest` writes to `target/semantic.json`, and it writes
nothing to `target/`.

```bash
sqb metrics schema
sqb metrics compile --metrics total_revenue --group-by metric_time__month
sqb metrics query --metrics total_revenue --group-by dim_users__country --format csv
```

```
dim_users__country,total_revenue
GB,49.75
```

Its stdout holds only the catalog, the SQL or the rows, and progress goes to stderr, so the
output can be piped or redirected.

## Subcommands

| Subcommand | What it does |
|------------|--------------|
| `schema [name]` | Lists the views, metrics and semantic models, or shows every definition `name` names in full |
| `compile` | Without query flags, validates the semantics. With query flags, prints the SQL answering the query. With `--view` and `--export`, prints the statements that materialize the view |
| `query` | Answers a metric query on the target's built relations and prints its rows, sorted |

## Query flags

`sqb metrics compile` and `sqb metrics query` take the same query flags as `sqlmetric compile`
and `sqlmetric query`.

| Flag | Description |
|------|-------------|
| `--metrics` | The metrics, comma-separated, such as `revenue,order_count` |
| `--group-by` | The dimensions to group by, comma-separated, such as `metric_time__month` |
| `--where` | A filter every metric applies, such as `"customer__is_employee = false"`; repeat for more |
| `--view` | The semantic view to ask; its default filters apply, and by default all its metrics and dimensions |
| `--sql` | Semantic SQL over a view, such as `"SELECT order__channel, revenue FROM sales GROUP BY 1"`, instead of the other query flags |
| `--start-time`, `--end-time` | The first and last moment of metric time to read, inclusive |
| `--context KEY=VALUE` | A caller value that `@@CTX:key` reads in a view's `rls` rules and default filters; repeat for more |
| `--dialect` | `compile` only: `duckdb` (default), `bigquery` or `databricks` |
| `--export` | `compile` only: with `--view` alone, print the statements that materialize the view's export |
| `--json` | `schema` and `compile`: print JSON for programs |
| `--format` | `query` only: `table` (default), `json`, `csv`, or `parquet`, which needs `--output` |
| `--output` | `query` only: a file to write the result to instead of stdout; it never overwrites a DuckDB database |

Every subcommand takes `--target`, whose built relations the semantics read (default: the
project's default target), and `--vars`, as `sqb compile` does.

## Where queries run

`sqb metrics query` runs on DuckDB and MotherDuck targets. It reads column types the project
doesn't declare from the target with `DESCRIBE` before it plans. For BigQuery and Databricks,
`sqb metrics compile --dialect` writes the SQL; SQLMetric refuses a query it can't translate yet
with `SM013`.

## Exit codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | The semantics have errors |
| 2 | The semantics could not be read |
| 3 | `schema` was given a name that names nothing |
| 4 | The metric query cannot be planned |
| 5 | The warehouse could not answer the query |
| 64 | The flags do not fit together |
