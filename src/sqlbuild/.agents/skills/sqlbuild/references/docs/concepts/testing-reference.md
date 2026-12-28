<!-- generated-by: sqlbuild skills -->

# Testing reference

> Test modes, parameterized cases, cursor windows, cost guards and time limits for SQL unit tests.

Online: https://sqlbuild.com/docs/concepts/testing-reference/

## Contents

- Test modes
- Parameterized cases
- Cursor windows in tests
- Empty-input tests
- Cost guards
- Running tests locally
- Skipping SQL analysis

Advanced unit test features and execution limits. Start with [Unit tests](testing.md)
for core syntax and mocking.

## Test modes

SQLBuild infers the mode from the actual CTE (`TEST (mode ...)` is optional; conflicting prefixes
fail compilation):

| Mode | Actual CTE | Expected CTE | Allowed extras |
| --- | --- | --- | --- |
| `model` | (model chain) | `__expected__<model>` | `__source__`, `__ref__`, `__seed__`, `__table_fn__`, `__assert__`, `__macro__` |
| `macro` | `__macro_actual__` | `__macro_expected__` | Helpers; `@py.*` / `@sql.*` in actual (and CTE-list `@sql.*` in `WITH`) |
| `udf` | `__udf_actual__` | `__udf_expected__` | Helpers; `__udf(...)` in actual |
| `table_fn` | `__table_fn_actual__` | `__table_fn_expected__` | Helpers; `__table_fn(...)` in actual |

Only the actual CTE (or `WITH` for CTE-list SQL macros) invokes the macro or function under test;
expected CTEs stay literal.

### Macro tests

```sql
TEST (mode macro, name "cents_to_dollars_rounds");

WITH
input_values AS (SELECT CAST(1250 AS BIGINT) AS amount_cents),
__macro_actual__ AS (
  SELECT @sql.cents_to_dollars(amount_cents) AS dollars FROM input_values
),
__macro_expected__ AS (SELECT CAST(12.5 AS DECIMAL(18, 2)) AS dollars)
```

- Expression and Python macros run inside `__macro_actual__` (column-list SQL macros pass a helper
  CTE as each `RELATION` argument).
- CTE-list SQL macros are invoked in the `WITH` list (supporting `__cte := name`), then selected in
  `__macro_actual__`.
- During `sqb build`, macro tests run before models that use the macro.

### UDF and table function tests

Call `__udf("name")(...)` inside `__udf_actual__` / `__udf_expected__`, or
`__table_fn("name")(...)` inside `__table_fn_actual__` / `__table_fn_expected__` (passing
`OVER (PARTITION BY ...)` for Python table functions).

<a id="table-function-tests"></a>

```sql
TEST (name "returns_customer_orders");

WITH
__table_fn_actual__ AS (
  SELECT order_id, order_status FROM __table_fn("table_fn__customer_orders")(1)
),
__table_fn_expected__ AS (
  SELECT 1 AS order_id, 'completed' AS order_status
)
```

### Functions in `sqb test`

`sqb test` creates session-scoped temporary copies of edited project functions so you can test
changes without running `sqb build` (leaving built target functions untouched):

| Adapter | Temporary copy |
| --- | --- |
| DuckDB, MotherDuck | `CREATE TEMP MACRO` (`temp.main.<name>`); Python UDFs registered per connection |
| PostgreSQL | `pg_temp.<name>` (requires direct connection or session-mode pool) |
| Snowflake | `CREATE TEMPORARY FUNCTION ...__sqb_test__<name>` (SQL and Python UDFs/table functions) |
| Databricks | `CREATE TEMPORARY FUNCTION __sqb_test__<name>` (SQL functions only) |
| BigQuery, SQL Server, ClickHouse | No temporary copy—calls the built function (`sqb build` first) |
| SQLite | Not applicable (no SQL functions) |

If a supported adapter refuses to create the temporary copy (for example missing privilege),
`sqb test` fails with `T006` instead of silently testing an older built function.

## Parameterized cases

### Native independent cases

Declare typed parameters (`string`, `integer`, `boolean`, `float`, or quoted exact `decimal`, with
optional `(type <t>, nullable true)`) and named `cases` in `TEST(...)`:

```sql
TEST (
  name "order_status_maps_source_states",
  parameters (source_status string, expected_status string),
  cases (
    completed (source_status "completed", expected_status "completed"),
    cancelled (source_status "cancelled", expected_status "excluded"),
  ),
);

WITH
__source__raw__orders AS (SELECT 1 AS id, @param("source_status") AS status),
__expected__stg_orders AS (SELECT 1 AS id, @param("expected_status") AS status)
```

Each case reports independently (`--case <name>` runs one). Parameters render as typed literals
before `@const`, `@enum`, and macros, so they can be passed into macros. Missing, extra, unused,
or raw-SQL/collection parameters fail compilation. Scenarios cannot be parameterized.

When cases do not need individual pass/fail rows, use a single `VALUES` helper CTE instead.

## Cursor windows in tests

Models calling `__cursor_start()` / `__cursor_end()` run over one wide default window (timestamp:
`1900-01-01` to `2999-12-31`, or `2262-01-01` for local Snowflake DuckDB runs; integer: `-1e15` to
`1e15`). Override the window in `TEST(...)` to test boundary logic:

```sql
TEST (name "daily_orders_skips_rows_outside_window", cursor_start "2026-02-01", cursor_end "2026-02-03");
```

Bounds are validated against each model's `cursor_type` and `cursor_grain`.

## Empty-input tests

Tests where every mock is empty (`WHERE FALSE`, `LIMIT 0`, `__EMPTY_FIXTURE()`) and the only check
is an empty `__expected__` or bare `SELECT` assertion are rejected by `SQBRTEST203` and excluded
from `SQBRTEST202`. Empty-input tests that assert concrete non-empty output (such as a zero-row
aggregate `COUNT(*) = 0`) are valid. Configure exceptions under
[Rule options](rules/configuration-and-selection.md#rule-options).

## Cost guards

Unit tests inline every unmocked model between mocks and the target model into one statement.

### Real-model limit

`[settings] unit_test_max_real_models` (default `10`; overridable in `sqlbuild_local.toml`) caps
unmocked models per test at compile time (macro/UDF/table-function tests are excluded). Mock
intermediate inputs with `__ref__<model>` or move multi-model pipelines to
[Scenarios](scenarios.md).

### Time limits

Default per-test timeout is `30s`. Precedence:

1. `--test-timeout` on `sqb test` or `sqb build`
2. `TEST(timeout "45s")`
3. `[targets.<target>.execution_limits] test_timeout`
4. `[settings] test_timeout` (`sqlbuild_local.toml`, then `sqlbuild_project.toml`)
5. Default `30s`

Accepts positive durations (`"45s"`, `"10m"`) or `"disabled"`. Counts warehouse execution time from
the first statement (excluding rendering, queueing where reported, and cleanup; see
[Per-item time limits](../cli/build.md#per-item-time-limits) and
[Duration limit](../cli/build.md#duration-limit)). Timed-out tests cancel active statements, report
`TIMEOUT`, and let remaining tests continue. For scenarios, see
[Scenario timeouts](project-configuration.md#unit-test-and-scenario-limits).

## Running tests locally

`sqb test` runs each SQL test in an in-memory DuckDB database or on the warehouse (precedence:
`--run-on` -> target `test_run_on` -> `[settings] test_run_on` -> `auto`):

| Mode | Behavior |
| --- | --- |
| `auto` (default) | Runs locally when [SQLBabel](https://github.com/sqlstack-io/sqlbabel) converts the comparison SQL; falls back to the warehouse otherwise (and retries on the warehouse if a runtime SQLBabel guard or DuckDB error triggers) |
| `local` | Runs locally only; unconvertible tests are not run (`T007`, exit `2` if no failure) |
| `warehouse` | Always runs on the warehouse |

- **Supported locally:** DuckDB projects run directly; Snowflake projects convert via SQLBabel,
  including SQL UDFs and table functions whose bodies read no table (each converted into a DuckDB
  macro, and calling other such functions), and Python UDFs when local Python matches
  `runtime_version` and installed `packages`. Other adapters, SQL functions whose bodies read a
  table or do not convert, Python table functions, unmocked warehouse relations, and non-UTC
  Snowflake session timezones (when SQL is timezone-sensitive) route to the warehouse.
- **Local session:** the local DuckDB runs in UTC with DuckDB's `statistics_propagation`
  optimizer turned off, which avoids an internal error DuckDB raises while running some joins
  ([duckdb/duckdb#27205](https://github.com/duckdb/duckdb/issues/27205)).
  This applies to local runs of `sqb test` and `sqb scenario test` only, never to DuckDB or
  MotherDuck targets.
- Run `sqb test --inspect` or `sqb test --explain` to see exact routing reasons (`T008` in `auto`
  when warehouse tests have no connection).

### Allowing known differences and overrides

In Snowflake projects, allow verified DuckDB/Snowflake differences (check `sqlbabel explain <name>`)
in `sqlbuild_project.toml`:

```toml
[testing.local]
allow = { hash = true }
```

Or add a local-only override file under `tests/overrides/` in SQLBabel's `FUNCTION()` format:

```sql
-- tests/overrides/hash.sql
FUNCTION (arguments (x VARCHAR), returns NUMBER(19,0), replaces HASH, dialect duckdb);
hash(x)
```

Allowances and overrides apply to local test runs only—never warehouse tests or builds.

## Skipping SQL analysis

Add `sql_analysis false` to `TEST(...)` for unparseable dialect SQL (subject to
`[settings] require_sql_analysis`; see
[Requiring SQL analysis](models/configuration.md#requiring-sql-analysis)). SQL tests
require a dialect with SQL analysis support.
