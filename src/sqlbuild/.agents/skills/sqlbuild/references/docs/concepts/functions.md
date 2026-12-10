<!-- generated-by: sqlbuild skills -->

# Functions

> User-defined functions and table functions managed as part of your project.

Online: https://sqlbuild.com/docs/concepts/functions/

## Contents

- Scalar UDFs
- Table functions
- References inside functions
- Functions in a build
- Change propagation
- Project layout
- Python function options
- Adapter support

Functions are SQL or Python definitions under `sql/functions/` that SQLBuild compiles and deploys to the warehouse alongside your models. They participate in the DAG: if a function definition changes, SQLBuild redeploys it, and every model that calls it directly treats the change as a change to its own query.

## Scalar UDFs

Scalar UDFs return a single value per row. They can be written in SQL or Python.

### SQL UDFs

Place SQL function files under `sql/functions/sql/`. Each file has a `FUNCTION()` header declaring arguments and return type, followed by a SQL expression body. The header accepts `description`, `arguments`, `returns`, `database`, `schema`, and `tags`; any other key fails compilation with `D002`, naming the key and its file and line. `description` is required: a function without one fails compilation with `P010` (see [Descriptions](models/configuration.md#descriptions)):

```sql
-- sql/functions/sql/udf__is_completed_order.sql
FUNCTION (
  description "Whether an order status counts as completed",
  arguments (order_status STRING),
  returns BOOLEAN,
);

order_status = 'completed'
```

### Python UDFs

Place Python function files under `sql/functions/python/`. Each file has exactly one function decorated with `@udf(...)`:

```python
# sql/functions/python/is_completed_order_py.py
from sqlbuild.functions import udf

@udf(
    arguments={"order_status": "STRING"},
    returns="BOOLEAN",
    runtime_version="3.11",
)
def main(order_status: str | None) -> bool:
    """Whether an order status counts as completed."""
    return order_status == "completed"
```

The function docstring is its description; `@udf(description="...")` overrides it. One of them is required, or compilation fails with `P010`. The docstring is deployed with the function body, so editing it redeploys the function; a `description=` value does not.

Python UDFs are deployed as warehouse-native functions (Snowflake Python UDFs, BigQuery remote functions, and so on). SQLBuild discovers `@udf` definitions statically without importing the module.

### Using scalar UDFs

Reference scalar UDFs in models with `__udf("name")`:

```sql
SELECT
  order_id,
  __udf("udf__is_completed_order")(status) AS is_completed
FROM __ref("stg_orders")
```

The function name is the file stem (filename without extension). `__udf()` resolves to the adapter-native function call at compile time.

## Table functions

Table functions return multiple rows and columns. Write them in SQL under `sql/functions/sql/` with a `returns table(...)` declaration, or in Python under `sql/functions/python/` with `@table_fn(...)`.

### SQL table functions

A SQL table function's body is a query:

```sql
-- sql/functions/sql/table_fn__customer_orders.sql
FUNCTION (
  description "Customer orders",
  arguments (p_customer_id INTEGER),
  returns table (
    order_id INTEGER,
    ordered_at TIMESTAMP,
    waffle_name VARCHAR,
    line_total_cents INTEGER,
    order_status VARCHAR,
    is_completed_order BOOLEAN
  )
);

SELECT
  order_id,
  ordered_at,
  waffle_name,
  line_total_cents,
  order_status,
  is_completed_order
FROM __ref("fact_orders")
WHERE customer_id = p_customer_id
```

### Python table functions

A Python table function receives one whole partition of its input rows as a data frame and returns a data frame of rows. Use it for per-group numerics that SQL expresses badly, such as smoothing a series or fitting a curve per customer. Place it under `sql/functions/python/`, with exactly one function decorated with `@table_fn(...)`:

```python
# sql/functions/python/smooth_payments.py
import polars as pl
from sqlbuild.functions import table_fn

@table_fn(
    arguments={"customer_id": "INTEGER", "paid_at": "FLOAT", "amount": "FLOAT"},
    returns={"customer_id": "INTEGER", "paid_at": "FLOAT", "amount_smoothed": "FLOAT"},
    runtime_version="3.12",
)
def main(payments: pl.DataFrame) -> pl.DataFrame:
    """Payment amounts smoothed over each customer's last three payments."""
    return payments.sort("paid_at").select(
        "customer_id",
        "paid_at",
        pl.col("amount").rolling_mean(3, min_samples=1).alias("amount_smoothed"),
    )
```

Call it with `OVER (PARTITION BY ...)` after the arguments. Each partition is one call of `main`:

```sql
SELECT s.*
FROM __ref("payments") p,
  __table_fn("smooth_payments")(p.customer_id, p.paid_at, p.amount)
    OVER (PARTITION BY p.customer_id) s
```

- `main` is a plain function: its frame has one column per argument, named after the argument. Test it with pytest like any other Python code.
- The frame is a polars `DataFrame` by default. Annotate the parameter as a pandas `pd.DataFrame` to receive pandas, or set `function_dataframe = "pandas"` under [`[defaults]`](project-configuration.md#defaults) to make pandas the project default. An annotation wins over the default. SQLBuild reads it through the file's top-level `import pandas` or `from pandas import DataFrame`; an annotation in quotes or imported under `if TYPE_CHECKING:` is not read, so the function gets the default.
- SQLBuild generates the warehouse handler and adds the packages the frame needs: `pandas`, and `polars` and `pyarrow` for polars.
- The returned frame must have exactly the `returns` columns. Otherwise the call fails with an error naming the missing, extra and repeated columns.
- Rows arrive in no particular order. Sort inside `main` when order matters.
- The call's rows don't belong to an input row: in them, the `PARTITION BY` columns of `p` hold the partition's value and its other columns are NULL. A condition such as `WHERE p.amount > 0` removes every row; select and filter the function's output columns, as `s.*` does above.
- In a model test, a [`__table_fn__smooth_payments` fixture](testing.md#mocking-table-functions-in-model-tests) stands for the call's whole output: write exactly the rows the call returns, and the model reads each fixture row once.

| Problem | Fix |
|---------|-----|
| A call without `OVER (PARTITION BY ...)` fails compilation | Add `OVER (PARTITION BY <columns>)` after the call |
| A polars function's `NUMBER(p, s)` argument (or `DECIMAL`, `DEC`, `NUMERIC`) with a scale above zero fails compilation | Declare it as `FLOAT`, or as `INTEGER` when it has no fraction |
| `returns` is not a column-to-type mapping, so compilation fails | Map each output column to its type |

Python table functions deploy on Snowflake only; other adapters reject them when the function is created (see [Adapter support](#adapter-support)).

### Why table functions exist

Table functions are designed as an alternative to final-layer views for cases where views don't push predicates efficiently. A view over `fact_orders` with a `WHERE customer_id = ?` filter may scan the entire table if the engine doesn't push the predicate down. A table function accepts the filter as an argument and guarantees the predicate is applied at execution time.

### Managed table function dependencies

Models call managed table functions with `__table_fn("name")(arguments...)`:

```sql
SELECT customer_id, order_id
FROM __table_fn("table_fn__customer_orders")(42)
```

The name must be double quoted and the second argument list is required, including for a zero-argument function. SQLBuild validates that the target exists, is a table function, and receives the declared number of arguments. A Python table function call also needs `OVER (PARTITION BY ...)`.

The reference creates a typed dependency in the project DAG. Selecting a consuming model also selects the required function, function changes propagate to consumers, and cycles through models and functions are rejected. SQLBuild treats the call as an opaque relation for SQL analysis and uses the function's declared `returns table(...)` columns for star expansion and terminal lineage.

Incremental state still belongs to the consuming model. A table function does not own a cursor interval or retain execution state.

### Using table functions

Applications and analysts can call the deployed warehouse function directly:

```sql
SELECT * FROM table_fn__customer_orders(42)
```

## References inside functions

SQL functions can reference the same resources as models:

| Reference | Syntax |
|-----------|--------|
| Model | `__ref("model_name")` |
| Seed | `__seed("seed_name")` |
| Source | `__source("source_name")` |
| Scalar UDF | `__udf("function_name")` |
| Table function | `__table_fn("function_name")(arguments...)` |

These references are resolved at compile time and create DAG edges. If a referenced model changes, the function is redeployed.

A SQL function uses macros, constants, and enums available from its file under `sql/functions/sql/`.
See [How Visibility Works](declaration-scopes/visibility.md) to limit declarations to one
function folder or to that folder and its children.

## Functions in a build

A build creates the functions its selected nodes call, and the functions those functions call. A
function that only an unselected upstream model calls belongs to that model's build: selecting
`orders_report` alone doesn't recreate the functions its upstream marts call.

`exclude`, on the command line or in a job, applies after called functions are added, so
`exclude = "kind:udf"` keeps every scalar UDF out of the build. A selected model that calls an
excluded function runs against the function already in the warehouse; when the function isn't
there, the model fails with `N010` naming it.

Deployed targets often leave functions to one functions job. Set `build_functions = false` on the
target and turn it back on in a job that selects only functions:

```toml
# orchestration/jobs/functions_job.toml
name = "functions_job"
description = "Create every function."
select = "kind:function"

[settings]
build_functions = true
```

Put the functions job in a [job group](orchestration/job-groups.md) with the jobs
whose models call the functions. A job under `false` creates and claims no function, so it waits
for the member that creates the functions its models call. Without such a member, its models call
the functions already in the warehouse.
[Building without functions](../cli/build.md#building-without-functions) lists every level that
sets it.

DuckDB and MotherDuck keep Python functions on each connection rather than in the warehouse.
There a build registers the Python functions its selected nodes call, directly or through an
unselected view, that it doesn't create itself, including those `exclude` matches and those
`build_functions = false` leaves out. It registers
them on each of its connections. The registration creates nothing in the warehouse and takes no
claim, and the plan lists those functions under **Registered for this connection**.

## Change propagation

If a function's body, dependencies, return contract, or runtime metadata changes, SQLBuild redeploys it.

A model that calls a changed function directly plans as `Function changed`, with `cause: function <name> changed`. The function change counts as a change to that model's own query, so the model's own `replay_on_change` decides how much history it reprocesses (forward-only by default). Models further downstream are not affected by the function change and continue forward. Functions have no replay setting of their own; to reprocess history when a function changes, set `replay_on_change` on the models that call it. See [Replay decisions](planning/replay-decisions.md).

## Project layout

```
sql/functions/
  sql/
    udf__is_completed_order.sql        # scalar SQL UDF
    table_fn__customer_orders.sql     # table function (returns table)
  python/
    is_completed_order_py.py      # scalar Python UDF (@udf)
    smooth_payments.py            # Python table function (@table_fn)
```

## Python function options

The `@udf` and `@table_fn` decorators accept these keyword arguments:

| Argument | Required | Description |
|----------|----------|-------------|
| `description` | Yes, unless the function has a docstring | What the function returns; overrides the docstring |
| `arguments` | Yes | Dict mapping argument names to SQL types |
| `returns` | Yes | `@udf`: SQL return type string. `@table_fn`: dict mapping each output column to its SQL type |
| `runtime_version` | Yes | Python runtime version (e.g. `"3.11"`) |
| `entry_point` | No | Function name to use as the entry point (defaults to the decorated function name) |
| `packages` | No | List of Python packages required at runtime |

`database`, `schema`, and `tags` are also accepted. Any other keyword fails compilation with `D002`, naming the keyword and its file and line.

## Adapter support

| Feature | DuckDB, MotherDuck | Snowflake | BigQuery | Databricks | PostgreSQL | SQL Server | ClickHouse | SQLite |
|---------|--------------------|-----------|----------|------------|------------|------------|------------|--------|
| SQL UDFs | Yes | Yes | Yes | Yes | Yes | Yes | Yes | No |
| Python UDFs | Yes | Yes | Yes | Yes | No | No | No | No |
| SQL table functions | Yes | Yes | Yes | Yes | No | No | No | No |
| Python table functions | No | Yes | No | No | No | No | No | No |

Creating a function the adapter doesn't support fails with an error naming the adapter and the function type.
