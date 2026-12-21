<!-- generated-by: sqlbuild skills -->

# Scenarios

> End-to-end tests that build real project graphs against coherent fixture data.

Online: https://sqlbuild.com/docs/concepts/scenarios/

## Contents

- Scenarios vs unit tests
- Authoring scenarios
- How scenarios execute
- Local scenario testing
- Limitations and details

Scenarios are end-to-end tests for a slice of your warehouse. You provide fixture inputs, SQLBuild
builds the real model graph into isolated physical tables, and compares the outputs and assertions.

```sql
-- tests/scenarios/revenue/daily_revenue_minimal.sql
SCENARIO (
  description "Daily revenue includes only successful payments",
  tags ["revenue"]
);

WITH
__ref__stg_orders AS (
  SELECT 1 AS order_id, 10 AS customer_id, 1 AS waffle_type_id, 2 AS quantity,
    CAST('2026-04-01 09:15:00' AS TIMESTAMP) AS ordered_at, 'completed' AS status
),
__ref__stg_payments AS (
  SELECT 1 AS payment_id, 1 AS order_id, 1700 AS amount_cents, 'credit_card' AS payment_method,
    CAST('2026-04-01 09:16:00' AS TIMESTAMP) AS paid_at, 'success' AS payment_status
  UNION ALL
  SELECT 2 AS payment_id, 2 AS order_id, 1050 AS amount_cents, 'credit_card' AS payment_method,
    CAST('2026-04-01 10:01:00' AS TIMESTAMP) AS paid_at, 'failed' AS payment_status
),
__expected__daily_revenue AS (
  SELECT CAST('2026-04-01' AS DATE) AS revenue_date, 1 AS order_count, 2 AS waffles_sold,
    1700 AS total_revenue_cents
),
__assert__all_orders_have_payments AS (
  SELECT * FROM __ref("fact_orders") WHERE payment_amount_cents IS NULL
)
```

## Scenarios vs unit tests

Use [unit tests](testing.md) for single-model or small-chain transformation logic. Use
scenarios when you want to test across many models with related entities:

- **Physical tables per step.** Each fixture and model materializes as its own table, instead of
  inlining the whole chain into one query. Use a scenario when a unit test hits the
  [real-model limit](testing-reference.md#cost-guards).
- **Real materializations.** Models execute in dependency order (incremental models run as full
  refresh).
- **Inspectable intermediates.** `--retain` keeps the scenario tables in the warehouse so you can
  query intermediate models when a check fails.

## Authoring scenarios

Put scenario files under `tests/scenarios/`, one file per scenario. Subfolders are organizational
only; the filename stem is the scenario name and must be unique across the project.

### Scenario format

Every scenario has a `SCENARIO()` header followed by a `WITH` list of CTEs. It must include at
least one fixture CTE and at least one `__expected__` or `__assert__` CTE.

| Prefix | Purpose |
|--------|---------|
| `__source__<name>` | Fixture source input. Use double underscores for two-part names (`__source__raw__orders`). |
| `__ref__<model>` | Fixture model boundary; stops upstream graph building at that model. |
| `__seed__<seed>` | Fixture seed override. Seeds without one load from their CSV files. |
| `__expected__<model>` | Expected output, compared order-insensitively on the listed columns; each row must appear as often as expected. |
| `__assert__<name>` | Zero-row assertion. Fails with any returned rows as diagnostics. |
| any other name | Helper CTE, readable by fixtures, expected CTEs, assertions, and other helpers. |

CTE naming, helper ordering, `__empty_fixture()`, and expected-column comparison follow the same
rules as [unit tests](testing.md). Two scenario-specific rules apply:

- Listing a column an expected model does not output fails planning with `S512`. Set
  `expected_columns "all"` in `SCENARIO()` to also require every model output column to be listed.
- Scenario SQL can use macros, enums, and constants visible from its directory under
  `tests/scenarios/`, plus public enums and constants visible to each `__expected__` model. See
  [How Visibility Works](declaration-scopes/visibility.md#tests-and-expected-output).

### `SCENARIO()` header

| Field | Description |
|-------|-------------|
| `description` | Required description of what the scenario verifies ([Descriptions](models/configuration.md#descriptions)) |
| `tags` | Optional list of string tags |
| `expected_columns` | Optional: `"listed"` (default) compares only listed columns; `"all"` requires every output column |
| `timeout` | Optional warehouse time limit, such as `"10m"` or `"disabled"`; overrides `[settings] scenario_timeout` and target `scenario_timeout` |

At the time limit, SQLBuild cancels the running statement, drops the scenario's relations (unless
`--retain`), and fails the scenario with `C417`.

## How scenarios execute

SQLBuild infers the model graph from `__expected__<model>` CTEs and `__ref(...)` calls in
`__assert__` CTEs (including through helpers), walking upstream until it reaches `__ref__`,
`__source__`, or `__seed__` boundaries.

Every run:

1. Drops leftover scenario tables in the active run namespace.
2. Materializes fixtures and loads required project seeds.
3. Builds required models in dependency order into isolated, prefixed relations.
4. Runs `__expected__` comparisons and `__assert__` queries.
5. Drops scenario relations unless `--retain` is set.

Independent scenarios run concurrently up to `--concurrency` or the project `concurrency` setting.
Runtime SQL for every run is written to `target/run/scenarios/<scenario_name>/`.

### Inspecting with `--retain`

```bash
sqb scenario test --select daily_revenue_minimal --retain
```

`--retain` keeps the scenario's warehouse relations and prints the logical-to-physical relation map
so you can query intermediate tables. Clean retained or orphaned scenario tables later with
`sqb janitor`.

### Parallel CI runs

Give each concurrent CI job a unique run namespace when jobs share a warehouse schema:

```bash
export SQLBUILD_SCENARIO_NAMESPACE="ci-${CI_RUN_ID}-${CI_JOB_ID}"
sqb scenario test
# Or for one invocation:
sqb scenario test --scenario-namespace "ci-${CI_RUN_ID}-${CI_JOB_ID}"
```

Namespaces can also be set in `sqlbuild_local.toml` or `sqlbuild_project.toml`:

```toml
[scenario]
run_namespace = "orders-job-123"
```

Precedence: `--scenario-namespace` > `SQLBUILD_SCENARIO_NAMESPACE` > `sqlbuild_local.toml` >
`sqlbuild_project.toml`.

- Values must be 1–128 ASCII letters, digits, hyphens, underscores, or periods (case-sensitive).
- Do not run two jobs with the same namespace at once; namespaces isolate names without locking.
- Give concurrent jobs separate working directories so they do not share `target/run/scenarios/`.
- Cleanup affects only the active namespace. `sqb janitor` still recognizes and cleans expired
  artifacts from every namespace; set retention longer than active scenario jobs.

## Local scenario testing

Scenarios can run locally against DuckDB with no warehouse connection:

```bash
sqb scenario test --run-on local
```

By default (`auto`), SQLBuild runs a scenario locally when
[SQLBabel](https://github.com/sqlstack-io/sqlbabel) converts all of its SQL (including fixtures),
and runs it on the warehouse otherwise. With `--run-on local`, a scenario that cannot run locally
fails the run. Set defaults with `[settings] scenario_run_on` or a target's `scenario_run_on`; see
[`sqb scenario test`](../cli/scenario.md#where-scenarios-run).

A local run creates `target/run/scenarios/<scenario_name>/local.duckdb`, converts and builds
fixtures, functions, and models in a UTC session, runs all checks, and leaves the DuckDB file under
`target/` for inspection. DuckDB projects run as authored; other non-Snowflake adapters run on the
warehouse.

### Fixtures that can't run locally

Write fixtures with literal values so they run locally:

```sql
WITH
__source__raw_orders AS (
  SELECT 1 AS order_id, PARSE_JSON('{"status": "open"}') AS payload
)
```

| Fixture | Refusal | Fix |
|---|---|---|
| Reads a warehouse table (`SELECT * FROM analytics.raw.orders`) | Unknown relation (or DuckDB error) | Rewrite the fixture with literal values |
| Uses SQL SQLBabel does not convert | SQLBabel refusal at the scenario file | Rewrite the fixture with literal values |
| Fails when DuckDB creates it | `fixture` with DuckDB's error | Fix the fixture SQL |
| Seed column of a type DuckDB can't hold (`GEOGRAPHY`) | `GEOGRAPHY (<seed>.<column>)` | Add a `__seed__<name>` fixture |
| Seed value its declared type can't hold | `X502` naming the CSV file | Fix the value in the file |

## Limitations and details

- Custom materializations are not supported in scenarios.
- Table models use the project's `table_promotion_mode`; enforced contracts require staged promotion
  (`K011` otherwise).
- Local runs compare `VARIANT` and `JSON` output columns by JSON value rather than exact type or
  formatting.
- In local runs, models read by other models need typed declared columns so conversion can resolve
  column names; otherwise the scenario runs on the warehouse.
- In local runs, a ref fixture column takes the type the model's enforced contract declares, so
  `'2024-01-05'` for a DATE column compares as a date. A value that can't convert, such as `'abc'`
  for a DATE column, fails compile with `B303`.
- Reference calls (`__ref`, `__source`, `__seed`, `__dbt_ref`) inside comments or quoted strings
  are ignored. A reference to a relation the scenario does not provide, or an unclosed string or
  comment, fails planning with `S511`.

See [`sqb scenario`](../cli/scenario.md) for full CLI flags and JSON output.
