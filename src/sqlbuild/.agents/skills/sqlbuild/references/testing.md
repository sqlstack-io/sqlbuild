# Testing: unit tests, scenarios, audits and Rules

| Tool | Checks | Runs against |
|---|---|---|
| SQL unit test (`TEST`) | Model, macro or function logic on mocked inputs | One query; `sqb test`, and before each model in `sqb build` |
| Scenario (`SCENARIO`) | End-to-end logic across a real model graph | Isolated warehouse relations, or local DuckDB replay |
| Audit | Properties of built data (nulls, uniqueness, business rules) | Staging data or each incremental delta, before it is published |
| Rule | Project conventions and SQL quality | Compile time, offline |

## Contents

- Writing a unit test
- Empty-input tests
- Cursor windows in tests
- Multi-model tests
- Fixtures that fail early
- Repeated cases
- Scenarios
- Audits
- Rules and formatting

## Writing a unit test

Files live under `tests/unit/` (any subfolder). Every file starts with a `TEST();` header followed
by CTEs. Header fields are optional; add them to set a name, cursor window, parameters or
`sql_analysis false`, and give every block of a file with several tests its own `name`. The
trailing `SELECT 1` is optional.
A test's name is its `name` or the file stem. Test names are globally unique across tests,
scenarios, models, sources, seeds, functions and Python nodes, so never name a test file after its
model (`test_stg_orders.sql`, not `stg_orders.sql`). Run one test with `sqb test <test name>` or
`sqb test test:<name>`; only `sqb test` and `sqb build` accept test selectors.

```sql
-- tests/unit/test_stg_orders.sql
TEST();

WITH
__source__raw__orders AS (
  SELECT 1 AS id, 100 AS customer_id, 'completed' AS status,
         CAST('2026-04-01 10:00:00' AS TIMESTAMP) AS ordered_at
),
__expected__stg_orders AS (
  SELECT 1 AS order_id, 100 AS customer_id, 'completed' AS status,
         CAST('2026-04-01 10:00:00' AS TIMESTAMP) AS ordered_at
),
__assert__no_null_ids AS (
  SELECT * FROM __ref("stg_orders") WHERE order_id IS NULL
)
```

| CTE prefix | Meaning |
|---|---|
| `__source__<name>` | Mock `__source("<name>")` |
| `__ref__<name>` | Mock `__ref("<name>")`; that model's real SQL does not run |
| `__seed__<name>` | Mock `__seed("<name>")` |
| `__table_fn__<name>` | Mock a table function invocation |
| `__macro__<name>` | Replace every `@<name>(...)` call |
| `__expected__<model>` | Expected rows of the model's real SQL, compared both ways on the listed columns only |
| `__assert__<name>` | Passes when the query returns zero rows |
| anything else | Helper CTE visible to mocks, `__expected__` and `__assert__` SQL |

An `__expected__<model>` CTE compares only the columns it lists, matched by name, so column order
does not matter and unlisted model columns are ignored. Row counts are always compared. Listing a
column the model does not output is a clear test error. When the expected CTE's columns are not
explicit (for example `SELECT *` from another CTE), SQLBuild compares every column by position.

Helper CTEs can read other helpers and mocks by CTE name (for example `__ref__stg_orders`), so
shared expected rows can live in one helper that both an `__expected__` CTE and an assertion use.

Macros work inside tests, so reusable mock generators such as `@py.mock_orders(count=5)` are normal.
Tests can also target a macro, UDF or table function directly: defining `__macro_actual__`,
`__udf_actual__` or `__table_fn_actual__` selects that mode without a `mode` header field; see
[docs/concepts/testing.md](docs/concepts/testing.md) for those modes.

## Empty-input tests

Do not write a test whose mocks are all empty (`WHERE FALSE`, `WHERE 1 = 0`, `LIMIT 0` or
`__EMPTY_FIXTURE()`) and whose only checks are an empty `__expected__` or a bare
`SELECT ... FROM __ref("<model>")` assertion. It cannot fail for a model whose rows come from its
inputs. Rule `SQBRTEST203` rejects it, and `SQBRTEST202` does not count it toward
`min_tests_per_model`, so it never satisfies the minimum. Mock representative rows and assert
concrete output instead.

An empty-input test is legitimate only when it asserts concrete output, for example a global
aggregate that must return one zero-valued summary row:

```sql
TEST (name "order_summary__empty_inputs_return_zero_row");

WITH
__source__raw__orders AS (
  SELECT CAST(NULL AS INTEGER) AS id, CAST(NULL AS INTEGER) AS amount WHERE FALSE
),
__expected__order_summary AS (
  SELECT 0 AS order_count, 0 AS total_amount
)
```

Reviewed exceptions go in `sqlbuild_project.toml` under `[rules.rule_options.SQBRTEST203]` as
`allowed_tests = ["<test name>"]`; they count toward the minimum, and stale entries are reported.
Do not add entries to get past the rule.

## Cursor windows in tests

Models that call `__cursor_start()` / `__cursor_end()` run in a test over one wide window, never
the model's build-time `cursor_start`/`cursor_end`: `1900-01-01 00:00:00` to `2999-12-31 00:00:00`
for timestamp cursors and `-1000000000000000` to `1000000000000000` for integer cursors. The
bounds render as the same typed literals as a real run, so date arithmetic such as
`DATEADD('day', -7, __cursor_start()::DATE)` keeps working and mocked rows are not filtered out.
Microbatch models run once over the whole window, not per batch.

To test windowing itself, declare the window in the header. Either key is optional; as in model
config, `cursor_start` is inclusive and `cursor_end` is exclusive:

```sql
TEST (name "daily_orders_skips_rows_outside_window", cursor_start "2026-02-01", cursor_end "2026-02-03");
```

The window applies to every model the test evaluates that uses the intrinsics. Values are checked
against each model's `cursor_type` and `cursor_grain` at compile time; invalid, misaligned or
inverted bounds, or a window on a test whose models do not use the intrinsics, are compile errors.

## Multi-model tests

Mock only the sources, give `__expected__` for the model you care about, and every intermediate
model runs from its real SQL. Mock an intermediate with `__ref__<name>` only when you deliberately
want to cut the chain there.

```bash
sqb test --select fact_orders --inspect   # offline: real models executed, mocks, gaps
sqb test --select fact_orders             # run
```

## Fixtures that fail early

With SQL analysis enabled, SQLBuild statically checks fixture shapes before connecting: missing
columns are reported with the test path and the models that read them. SQLBuild never invents
missing fixture values. Cast literal fixture values to the types the model expects
(`CAST('2026-04-01' AS DATE)`), and give every column the model reads.

On failure, reports show unexpected and missing row counts with bounded samples, and the changed
columns when exactly one row differs each way.

## Repeated cases

| Pattern | Result |
|---|---|
| Several `TEST` blocks in one file | One result per block |
| A `VALUES` or macro case table | One aggregate result |
| `parameters (...)` plus named `cases (...)` in the header | One result per named case |

```sql
TEST (
  name "order_status_maps_source_states",
  parameters (source_status string, expected_status string),
  cases (
    completed (source_status "completed", expected_status "completed"),
    cancelled (source_status "cancelled", expected_status "excluded"),
  ),
);
```

## Scenarios

Use scenarios when a single test query becomes unwieldy: coherent customers, orders, payments and
refunds across many models. Files live under `tests/scenarios/` (one scenario per file; the stem
is its unique name), with a `SCENARIO (description "...", tags [...]);` header and the same CTE
conventions.

```bash
sqb scenario test --select daily_revenue_minimal           # locally when its SQL converts
sqb scenario test --run-on local                           # every scenario in DuckDB
sqb scenario test --run-on warehouse                       # build in isolated warehouse relations
```

Local runs convert each fixture CTE with SQLQuack, as unit tests do, so CI can run scenarios
without warehouse credentials. Write fixtures with literal values: a fixture that reads a
warehouse table can't run locally.

## Audits

Built-ins: `not_null`, `unique`, `accepted_values (values [...])`,
`relationships (to "<model>", field "<column>")`. Attach them in the model's column schema:

```sql
MODEL (
  materialized table,
  columns (
    order_id (audits [not_null, unique]),
    status (audits [accepted_values (values ["placed", "completed", "cancelled"])]),
  ),
);
```

- `error` severity blocks publication (the staging table is not swapped in, or the delta is not
  applied); `warn` reports and continues. Override per audit: `not_null (severity error)`.
- Custom generic audits live in `audits/generic/`; one-off singular audits in `audits/singular/`
  with an `AUDIT (name "...", severity error);` header and a query returning failing rows.
  Singular audits attach to the most downstream model they reference.
- Measurement audits compare metrics with warning and error thresholds.
- `sqb audit --select <models>` runs audits on their own.

## Rules and formatting

Rules are compile-time checks over SQL, models, dependencies, contracts, tests and paths. They run
during `sqb compile` and block artifacts when they fail.

```bash
sqb rules list                    # catalogue
sqb rules show <code>             # what a rule checks and how to fix it
sqb rules run <code-or-family> --select <models>
sqb format --check                # report formatting changes without writing
sqb format --select <models>      # rewrite deterministically
```

Fix the underlying issue rather than suppressing a finding; intentional exceptions are covered in
[docs/concepts/rules/findings-and-exceptions.md](docs/concepts/rules/findings-and-exceptions.md).

Full reference: [docs/concepts/testing.md](docs/concepts/testing.md),
[docs/concepts/scenarios.md](docs/concepts/scenarios.md), [docs/concepts/audits.md](docs/concepts/audits.md),
[docs/concepts/rules.md](docs/concepts/rules.md), [docs/cli/test.md](docs/cli/test.md).
