<!-- generated-by: sqlbuild skills -->

# Unit tests

> Check a model's logic on rows you write, by mocking its inputs and comparing its output.

Online: https://sqlbuild.com/docs/concepts/testing/

## Contents

- Test files and headers
- CTE conventions
- Multi-model tests and mocking
- Fixture columns
- Mocking table functions in model tests
- Macros, enums, and constants in tests
- Assertions
- Running tests

A unit test checks a model's SQL on synthetic rows without building tables. Mock the model's inputs
with CTEs, and SQLBuild runs the real model SQL and compares its output in both directions against
`__expected__<model>`:

```sql
-- tests/unit/test_stg_orders.sql
TEST();

WITH
__source__raw__orders AS (
  SELECT 1 AS id, 100 AS customer_id, 3 AS quantity, 'completed' AS status
),
__expected__stg_orders AS (
  SELECT 1 AS order_id, 100 AS customer_id, 3 AS quantity, 'completed' AS status
)
```

For end-to-end tests over physical warehouse relations, see [Scenarios](scenarios.md).
For macro/UDF/table-function modes, parameterized cases, timeouts, and local DuckDB execution, see
[Testing reference](testing-reference.md).

## Test files and headers

Place `.sql` unit tests anywhere under `tests/unit/`. Each test starts with `TEST(...)` (all fields
optional; a single-test file defaults to its filename stem, while multi-test files require unique
`name "..."` per block) and ends after its last CTE (optional trailing `SELECT 1`):

```sql
TEST (name "completed_orders_only");

WITH
__source__raw__orders AS (SELECT 1 AS id, 'completed' AS status),
__expected__stg_orders AS (SELECT 1 AS order_id, 'completed' AS status)

TEST (name "cancelled_orders_excluded");

WITH
__source__raw__orders AS (SELECT 1 AS id, 'cancelled' AS status),
__expected__stg_orders AS (SELECT 1 AS order_id, 'cancelled' AS status)
```

Test names share the project-wide resource namespace (cases of a
[parameterized test](testing-reference.md#native-independent-cases) share its name).
`TEST(...)` also configures [mode](testing-reference.md#test-modes),
[cursor windows](testing-reference.md#cursor-windows-in-tests),
[time limits](testing-reference.md#time-limits), and
[skipping SQL analysis](testing-reference.md#skipping-sql-analysis).

## CTE conventions

| Prefix | Purpose |
| --- | --- |
| `__source__<name>` | Mock `__source("<name>")` |
| `__ref__<name>` | Mock `__ref("<name>")` (replaces the model's SQL) |
| `__seed__<name>` | Mock `__seed("<name>")` (replaces the seed's CSV file) |
| `__table_fn__<name>` | Mock `__table_fn("<name>")(...)` |
| `__macro__<name>` | Mock `@py.<name>(...)` or `@sql.<name>(...)` |
| `__expected__<name>` | Expected output of a model (compared by column name, in any order, with each row appearing as often as expected; unlisted model columns ignored) |
| `__assert__<name>` | Assertion (passes when query returns zero rows) |
| any other name | Helper CTE shared by mocks, expectations, and assertions (unreferenced helpers are omitted) |

- **CTE syntax:** Names must be unquoted ASCII identifiers (never starting with `__helper__`);
  expected CTEs must be plain `SELECT`s (optional set ops, no nested `WITH` or `SELECT *` except
  `SELECT * FROM __empty_fixture()`) with unique, named columns. In every test mode, name each
  expected column once, as a plain column or an alias such as `CAST(x AS VARCHAR) AS x`; a test
  that leaves a column unnamed or repeats a name fails before it runs.
- **Semi-structured columns:** On Snowflake, a model column declared `VARIANT`, `OBJECT` or `ARRAY`
  is compared by its JSON text (`TO_JSON`), locally and in the warehouse, so both runs agree.
  Values that compare equal but are written differently, such as `1` and `1.0`, differ.
- **References in test CTEs:** `__expected__`, `__assert__`, and helpers can call `__ref()`,
  `__source()`, `__seed()`, and `__dbt_ref()`. Mocked names read the mock CTE; unmocked `__ref()`
  runs the real model SQL; `__source()`, `__seed()`, and `__dbt_ref()` must be mocked (`P013` on
  unresolved refs or cycles, `P012` on malformed calls). Mocks reference other mocks by CTE name
  (e.g. `FROM __ref__stg_orders`).
- **Seeds:** A model's unmocked `__seed("<name>")` reads the seed's CSV file with its declared
  column types and null values, as `sqb seed` loads it. The test never reads the seed's table. A
  `__seed__<name>` mock replaces the file.
- **Seed files in test CTEs:** Once a model reads a seed from its file, the test's `__expected__`,
  `__assert__` and helper CTEs read the same rows through `__seed("<name>")`.
- **Large seed files:** A seed file over 256 KiB or 1,000 rows fails the test, naming the seed.
  Mock it with a `__seed__<name>` CTE holding the rows the test needs.
- **Repeated rows:** A row the model returns more or fewer times than the expected CTE lists counts
  as unexpected or missing, so actual `1, 2, 2` fails against expected `1, 1, 2`. Macro, UDF and
  table function tests compare their columns by position the same way.
- **Failure output:** Reports missing and unexpected row counts with up to 3 sample rows (lining up
  changed columns when one row differs in each direction) and saves the full comparison SQL under
  `target/run/tests/`.

## Multi-model tests and mocking

Mock upstream sources (or intermediate models/seeds via `__ref__` / `__seed__`) and assert on any
downstream model—SQLBuild runs every unmocked model in between. One test can also define multiple
`__expected__<model>` CTEs, evaluated in dependency order:

```sql
TEST();

WITH
__source__raw__orders AS (
  SELECT 1 AS id, 100 AS customer_id, 2 AS waffle_type_id, 3 AS quantity, 'completed' AS status
),
__source__raw__payments AS (
  SELECT 10 AS payment_id, 1 AS order_id, 2850 AS amount_cents, 'card' AS method, 'success' AS status
),
__seed__waffle_types AS (
  SELECT 2 AS waffle_type_id, 'Liege' AS waffle_name, 950 AS price_cents
),
__expected__fact_orders AS (
  SELECT 1 AS order_id, 100 AS customer_id, 2850 AS payment_amount_cents, 'card' AS payment_method
)
```

Run `sqb test --select fact_orders --inspect` offline to inspect mocked inputs, executed real
models, and unresolved leaf dependencies. Real-model chains are bounded by
[Cost guards](testing-reference.md#cost-guards).

## Fixture columns

When SQLBuild knows a relation's schema, nullable columns omitted from a fixture are filled with
typed `NULL`s (`CAST(NULL AS <type>)`) and `NULL AS col` projections inherit the declared type.
Supply `nullable false` columns and untyped columns yourself; unknown columns fail compilation.

To mock an empty contracted relation (or an empty contracted `__expected__` CTE), write
`SELECT * FROM __empty_fixture()`.

## Mocking table functions in model tests

Use `__table_fn__<name>` to replace a managed table function call without deploying it (to test the
table function itself, see [Table function tests](testing-reference.md#table-function-tests)):

```sql
TEST();

WITH
__table_fn__customer_orders AS (
  SELECT 101 AS order_id, 42 AS customer_id, 2500 AS amount_cents
),
__expected__customer_order_totals AS (
  SELECT 42 AS customer_id, 2500 AS total_cents
)
```

- **Without `OVER`:** Joins fixture rows once per input row before it in `FROM`.
- **With `OVER (PARTITION BY ...)`** (such as Python table functions): Returns the fixture's whole
  output once regardless of input row count; earlier `FROM` columns read as `NULL` except matching
  `PARTITION BY` columns.

## Macros, enums, and constants in tests

Tests can call macros, enums, and constants visible from their own folder under `tests/unit/`, plus
file-based macros, enums, and constants visible to models they define `__expected__` output for
(never `MODEL()`-private values; see
[How Visibility Works](declaration-scopes/visibility.md#tests-and-expected-output)).
Test-only helper macros belong in a `_sqlbuild/_macros/` folder under the test directory (not
project-wide `sql/macros/`, which fails with `S024`).

### Macro mocking

Replace `@py.<name>(...)` or `@sql.<name>(...)` calls in tested model SQL using `__macro__<name>`
(a single `SELECT` of one string literal; no `sql.`/`py.` prefix):

```sql
TEST();

WITH
__macro__country_filter AS (SELECT 'country_code = ''US'''),
__source__raw__orders AS (SELECT 1 AS id, 'US' AS country_code),
__expected__stg_orders AS (SELECT 1 AS order_id)
```

## Assertions

An `__assert__<name>` CTE passes when it returns zero rows (can be used alone or alongside
`__expected__`, and must reference at least one real executed model—mock-only assertions fail with
`P013`):

```sql
TEST();

WITH
__source__raw__orders AS (SELECT 1 AS id, 100 AS customer_id, 'completed' AS status),
__assert__order_ids_are_not_null AS (
  SELECT * FROM __ref("stg_orders") WHERE order_id IS NULL
)
```

## Running tests

Tests run automatically before their target models in `sqb build`, or standalone with `sqb test`:

```bash
sqb test
sqb test --select stg_orders
```

`sqb test` also runs project pytest suites under `tests/python/nodes/`, `tests/python/providers/`,
and `tests/orchestration/`; `sqb build` never runs them ([Python tests](../cli/test.md#python-tests)).
