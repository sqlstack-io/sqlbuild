# DuckShop

DuckShop is the online shop of Mallard & Co., a fictional company that sells duck-themed home goods:
rubber ducks (collectible series and limited editions), duck-print textiles, decoys, pond and garden
supplies, and bath goods. It is written as a dense SQLBuild project in Snowflake SQL, and is a
realistic corpus for exercising the SQLBuild compiler, Rules, unit tests and scenarios, and for
testing translation from Snowflake SQL to other dialects.

The theme lives only in the data and descriptions: product lines named after duck species
(Mallard, Pintail, Teal, Eider, Merganser), warehouses such as The Pond and The Nest, and loyalty
tiers from Duckling to Golden Duck. Model, column and source names stay conventional, and the
business mechanics are those of any multi-region online shop.

Everything in it is synthetic: order references use a `DS-O-` prefix, email addresses use
`example.com`-style domains, and every brand, carrier and product name is invented.

## Layout

```text
benchmarks/duckshop/
├── project/      the SQLBuild project (Snowflake adapter), with its data loaders in python/nodes/loaders/
├── scripts/      tooling that is not part of the project: the construct census, cleanup SQL, the
│                 core-only copy and edge-case expectation capture
├── tests/        offline checks for the synthetic data loaders
└── RUNBOOK.md    loading, building and testing on Snowflake, running scenarios locally, and cleaning up
```

## Domain

- Storefront regions: EU (GBP and EUR), US (USD), APAC (JPY and AUD) and MENA (KWD), so currencies
  with 0, 2 and 3 minor-unit digits all occur. Warehouses: The Pond (`Europe/London`), The Nest
  (`America/New_York`) and The Marsh (`Australia/Sydney`).
- Raw tables are append-only change logs with `_op`, `_seq` and `_loaded_at`. Staging keeps the
  latest surviving version of each key with `QUALIFY ROW_NUMBER()`, through the `cdc_latest`
  CTE-list macro.
- Payloads arrive as `VARIANT`, `OBJECT` and `ARRAY` columns, plus raw JSON text that needs
  `TRY_PARSE_JSON`. Money is in integer minor units with an ISO currency. Timestamps arrive as
  `TIMESTAMP_TZ` with offsets, epoch milliseconds in JSON, warehouse-local `TIMESTAMP_NTZ` with an
  IANA zone, and one deliberately session-dependent `TIMESTAMP_LTZ`.

## Project shape

The core project, without the [edge-case area](#edge-cases):

- 252 models: 99 staging, 81 intermediate, 66 marts and 6 snapshots. Marts are grouped by area:
  core, orders, customers, catalogue, inventory, fulfilment, support, clickstream, growth,
  finance, partners and executive.
- 5 seeds, 2 SQL functions (a scalar UDF and a table function) and a Python UDF.
- SQL and Python macros, folder-scoped constants and enums, generic and singular audits, model
  schemas, hooks, incremental models with cursor windows, and snapshots with both strategies.
- Rules select `SQLCLEAN`, `SQBRGRAPH`, `SQBRCONTRACT`, `SQBRTEST` and the project's own
  `XSQBRDUCK` rules, with reviewed exceptions in `sqlbuild_project.toml`. Every model must have at least one unit test (`SQBRTEST202`).

## Tests and scenarios

`tests/unit/` mirrors `sql/models/` and holds 266 core unit tests:

- 260 model tests, including cursor-window tests on incremental models, a table-function mock, a
  macro mock, a fixture built by a test-only Python macro, an empty fixture for a contracted
  source, and a file with two `TEST` blocks;
- 3 macro tests, 2 UDF tests and 1 table-function test, most driven by `VALUES` case tables;
- assertions in 98 tests, including a key check on every mart.

`tests/scenarios/` holds 8 core scenarios: one each for catalogue, clickstream, orders, fulfilment,
support and inventory, and two that cross areas (a regional scorecard, and campaign return on ad
spend). Two use `expected_columns "all"`. Expected values are derived by hand from the fixtures,
and every test and scenario passes on Snowflake (see [Status](#status)). Unit tests and scenarios
read only their own fixtures, so they do not depend on the synthetic data, and run locally from
those fixtures without Snowflake.

```bash
cd benchmarks/duckshop/project
sqb test --inspect
```

## Synthetic data

Every raw source is a managed source with a Python loader in `project/python/loaders/`, run by
`sqb load` (or automatically by `sqb build`). The loaders generate one coherent world: about 300
customers, 120 SKUs and 1,200 orders between January and March 2026, with the payments, refunds,
shipments, returns, stock movements, clickstream sessions, support tickets, campaigns and partner
messages that follow from them, about 60,000 rows in all.

- Generation is deterministic: every table draws from its own stream seeded from a fixed seed, so
  the same code version always produces the same rows. The `data_scale` project variable
  multiplies volume (`"1"` by default).
- Change logs carry inserts, updates and deletes with `_op`, `_seq` and `_loaded_at`. Some versions
  arrive days late or out of order, and some are delivered twice.
- JSON payloads have missing keys, JSON nulls next to SQL NULLs, nested arrays, numbers sent as
  strings and odd precision. Partner order messages come in two payload versions, some with a
  JSON-null order id and the id nested elsewhere.
- Timestamps carry offsets from nine time zones, with orders, stock movements and delivery slots on
  the 2026 daylight-saving changes, including wall-clock times that do not exist. Web sessions run
  past midnight, and a few events arrive a day or two late.
- Support tickets and comments contain order references, phone numbers, email addresses and
  contact reasons for the regular-expression models to find.

`tests/test_synthetic_data.py` checks the loaders offline: determinism, the declared column shape
of every managed source, staging keys and audited columns, references between tables, and the edge
cases above. It needs only `pytest` and `pyyaml`:

```bash
uv run --isolated --no-project --with pytest --with pyyaml pytest benchmarks/duckshop/tests
```

See [RUNBOOK.md](RUNBOOK.md) for loading, building and testing on Snowflake.

## Edge cases

The edge-case area holds small, hand-picked cases for SQL whose results are easy to get subtly
wrong when translating Snowflake SQL or replaying it on another engine. It lives beside the core
project and does not change it:

- models in `sql/models/staging/edge_cases/`, `sql/models/intermediate/edge_cases/` and
  `sql/models/marts/edge_cases/`, each tagged `edge_case`. The `XSQBRDUCK002` Rule fails a model in an
  `edge_cases` folder without the tag, or a model with the tag outside one;
- unit tests in the matching `tests/unit/<layer>/edge_cases/` folders and scenarios in
  `tests/scenarios/edge_cases/`;
- raw `edge__*` sources in `sql/sources/edge_cases.yml`, loaded by `python/nodes/loaders/edge_cases.py` from
  fixed rows that `data_scale` does not change, so core data and core expectations stay the same,
  and an inline `edge__return_reasons` source one folder down, in `sql/sources/edge_cases/returns.yml`,
  which `stg_edge_return_reasons` reads;
- seeds in `sql/seeds/edge_cases/`, tagged `edge_case`, whose CSV files spell values that are easy
  to read wrongly, such as `yes`/`no` booleans, empty numbers and quoted commas;
- Python functions in `sql/functions/python/edge_*.py`, tagged `edge_case`, and their tests in
  `tests/unit/functions/python/test_edge_*.sql`;
- a SQL function calling another, `sql/functions/sql/edge_cases/edge_next_two_quantities.sql`,
  whose test `tests/unit/functions/sql/edge_cases/test_edge_next_two_quantities__adds_two.sql` runs locally
  and reads `rpt_edge_scheduled_function`, which calls it;
- a SQL table function, `sql/functions/sql/edge_basket_lines_for.sql`, and a JavaScript function,
  `edge_running_peaks`, that a pre-hook of `int_edge_basket_running_peaks` creates
  (`sql/models/intermediate/edge_cases/_sqlbuild/_hooks/sql/`) and SQLBuild does not declare;
- jobs, job groups and sensors in `orchestration/*/edge_cases/`, among them
  `edge_named_warehouse_job`, which names a warehouse only the `edge` target defines and is limited
  to that target and adds its own `query_tag` text, which `rpt_edge_channel_reasons` replaces with
  the model's own, `edge_functions_excluded_job`, which selects a model and excludes the Python
  functions it calls, which DuckDB still registers on each connection,
  `edge_functions_not_built_job`, which turns `build_functions` off so it neither creates nor claims
  the functions its model calls, `edge_job_variables_job`, which sets two variables so a build
  naming it with `--vars` for one keeps the job's other, and the snapshot jobs one folder deeper, in `orchestration/jobs/edge_cases/snapshots/`,
  so `jobpath:edge_cases` reaches a subfolder;
- a declared variable, `edge_delivery_batch`, in the project file's edge-case block, with a default
  and allowed values that the edge snapshot job's `vars` and the runbook's `--vars` stay inside.

It has 212 models (21 staging, 166 intermediate, 25 marts), 6 Python functions, a SQL table
function, a hook-created JavaScript function, 243 unit tests and 9 scenarios, in nine groups:

| Group | Covers |
|-------|--------|
| Semi-structured | JSON null against SQL NULL and missing keys; document text with sorted, case-differing and escaped keys; JSON number fidelity and casts out of `VARIANT`; path-like keys (`''`, `*`, `$`-prefixed, dotted) with `GET` and `GET_IGNORE_CASE`; `OBJECT_CONSTRUCT_KEEP_NULL`, `OBJECT_INSERT`, `OBJECT_DELETE`, `OBJECT_PICK`; array builders, `ARRAY_EXCEPT` and number spellings in `ARRAY_POSITION`; `FLATTEN` outer; a scalar subquery beside `ARRAY_SIZE` of a path into a `VARIANT`; lenient and malformed `TRY_PARSE_JSON`; typed lambdas; whole numbers written with zero fractions, numbers with two decimal points and numbers past 38 digits; `FLATTEN` `RECURSIVE` paths for keys holding `$`, `-`, `@`, `[`, spaces and non-ASCII letters; `PARSE_XML`, `XMLGET` and `CHECK_XML` over small documents, including an empty element |
| Ordering through arrays | an unordered `ARRAY_AGG` ranked under `LIMIT` by position, by name, through `IFF` and over `UNION ALL`, with fixtures whose pick does not depend on element order; order-free reads (`ARRAY_SIZE`, `ARRAY_CONTAINS`, `ARRAYS_OVERLAP`, `ARRAY_DISTINCT` of `ARRAY_CAT`, `FLATTEN` values through a CTE); `SELECT DISTINCT` over arrays repeated in different orders; `ARRAY_APPEND`, `ARRAY_INTERSECTION`, `ARRAY_SLICE` with negative bounds, `TO_ARRAY` and bracket array literals |
| VARIANT comparisons | `ARRAY_MAX`, `ARRAY_MIN` and `ARRAY_REVERSE` over arrays mixing numbers, strings, booleans, JSON nulls and integers past 2^53; `MAX` across kinds and non-ASCII strings; `=` and `EQUAL_NULL` for `1`, `"1"` and `1.0`, reordered keys, JSON null and DATE or TIMESTAMP values held in a `VARIANT` against their text; `MIN_BY` and `MAX_BY` of `VARIANT` values; `PARTITION BY`, `SELECT DISTINCT` and `ARRAY_AGG(DISTINCT)` over `VARIANT`; JSON nulls in `ARRAY_REMOVE`, `ARRAY_DISTINCT` and `ARRAYS_OVERLAP`; decimals with trailing zeros in `ARRAY_CONTAINS` and `ARRAY_POSITION`; `OBJECT_CONSTRUCT(* EXCLUDE ("note"))` |
| Dates and times | `TRY_TO_TIMESTAMP_NTZ` and its siblings over free text; epoch milliseconds as numbers and text; daylight-saving gaps and overlaps; fractional offsets; nanosecond truncation and epoch parts after 2242; pre-1970 text with sub-microsecond digits; date-part normalisation; month ends and leap days; week numbering across a year; sentinel timestamps; `DATEADD` past the end of a test's open cursor window, in a chained test whose upstream step lists some of its columns; a cursor window that touches no row, expected as an empty fixture; `TRY_TO_DATE` with numeric and month-name formats over unpadded fields, two-digit years, ISO `T` and `Z`, trailing letters, a long s, mixed separators and runs of spaces; text read as `TIMESTAMP_TZ` and `TIMESTAMP_LTZ` with `T`, `Z`, `+00:00`, `+0000`, `+09:00` and `-05:30`, back as the UTC instant, date, year and day start, and compared with text, `TIMESTAMP_NTZ` and `DATE`; `FIRST_VALUE` of a zoned value as a `DATE`; `DATEADD` and `TIMEADD` on `TIME(3)` and the type they return; `DATEDIFF` across units; `TIME(9)`, `FF3` and bare `FF` formats truncating; `DATE`, `TO_TIME`, `TRY_TO_TIMESTAMP` and `TO_TIMESTAMP_LTZ` of clock text, and `CURRENT_DATE` and `SYSDATE` read only for facts that hold on any day |
| Ordering, numbers and text | NULL ordering under `DESC`; ties in ordered aggregates, `MAX_BY`, `MODE` and `ANY_VALUE`; default window frames; `UNION ALL BY NAME`; `ROUND` half-way values, decimal division, `MOD` and 38-digit amounts; integers past 2^53 against `FLOAT`; regular expressions and backslash escapes, and a scoped SQL macro collapsing whitespace whose body opens with a block comment and holds a line comment; a scoped SQL macro, `horner_ratio`, whose body nests polynomials in a subquery item without an alias, which a second `sqb format` leaves unchanged; `LIKE ... ESCAPE` and `ILIKE ANY`; `SPLIT_PART` and `SUBSTR` before the start; `NOT IN` with a NULL; names in many scripts; `JOIN ... USING` between `NUMBER(18,0)`, `NUMBER(38,0)` and text keys, with the types of the merged and qualified keys; NULL arithmetic and the types of NULL, decimal and exponent literals, `COUNT`, `ROW_NUMBER`, `%` and `NULLIF`; `MEDIAN` at scales 0 to 15; `DIV0` by literal zeros; `MODE`, `MEDIAN` and `COUNT_IF` over no rows; aggregates inside window functions and `QUALIFY`; `ROLLUP` totals; `TRUNC` of `FLOAT`; infinity words in other scripts; `CASE` without `ELSE` and `DECODE` over text; regular expressions with a `?` after a lazy quantifier, classes opening with `]`, empty matches and `.` against a carriage return; case-insensitive matches outside ASCII; `ILIKE` with a long s; `JAROWINKLER_SIMILARITY` of accented names in both cases; Base64 text with line feeds; `STARTSWITH`, `ENDSWITH`, `SUBSTRING`, `POSITION` with `IN` and with a comma, `CHARINDEX`, `CHR`, `REGEXP_SUBSTR_ALL`, `::STRING` and `CAST ... AS STRING`; `HEX_ENCODE`, `HEX_DECODE_STRING`, `TRY_HEX_DECODE_STRING` and `TRY_BASE64_DECODE_BINARY`; a comment attached to a text literal; `FLOOR` with and without a scale, `BITAND`, `ZEROIFNULL`, `::BIGINT` and `::DOUBLE`; `IS NOT DISTINCT FROM` and `EQUAL_NULL`; a comma join after an explicit join; `HASH_AGG` read in two row orders |
| Lineage and analysis | clauses whose columns decide rows without being output (`WHERE`, `QUALIFY`, `GROUP BY` by position and `ALL`, `ORDER BY` under `LIMIT`, `EXISTS`, a `FLATTEN` input, `ROLLUP` by position, `EXCEPT` under `LIMIT`); `RIGHT JOIN ... USING`, `NATURAL JOIN`, a `USING` key under a later outer join, and unmatched `ASOF JOIN` rows; `CONNECT BY` beside a column named `level`; a recursive CTE without `RECURSIVE` whose columns shift per iteration; `LAST_DAY` with a date part; positional columns and the names Snowflake gives unaliased expressions; `TEXT(5)` and widened `COUNT` contracts, and a contract spelling numbers as `BYTEINT`, `FLOAT4` and `FLOAT8`; `LAG` and `LEAD` with one, two and three arguments; a comma-joined `LATERAL` whose nested derived table reads the left item; relations aliased `first` and `last`, one without `AS`, the words of Snowflake's read-order clauses; untyped and typed `FILTER` lambdas over `ARRAY_AGG` in a grouped query; column expression ranges in compiled SQL that SQL and Python macros, a variable and cursor bounds rewrote, and columns qualified by their reference call, whose ranges are dropped; a scoped Python macro listing a source's declared columns, quoted camelCase names included, through `ctx.columns`, another listing with their types the columns the compiler infers for a model that declares none or declares only its key without an enforced contract, and one renaming them that falls back to every column unrenamed when a model lists none; an expected CTE that joins and filters through `__ref()` of the mocked model; a bare `GROUP BY` key that only a joined source declaring no columns can hold; `ORDER BY` of an aggregate's output name that an ungrouped input column also has; a column description holding the literal text `$${tier}` |
| Python functions | volatile tokens and numbers from a column, a constant and no argument, and `DIV0` of a volatile call beside look-alike names, checked by assertions that hold for any values; a handler answering NULL input without `STRICT`; Python `None` as JSON null, and datetimes, Decimals and integers past 2^53 handed to `VARIANT` and `FLOAT` results; a function declaring the Python the local runs use, called by a model a scenario checks, so the scenario runs it in DuckDB |
| Scenarios and lifecycle | typed values across model boundaries; a view with an enforced contract over a source without one, whose created column names are checked; a table selecting every column of a source that declares none, created in its contract's column order; `VARIANT` expected output; a star under a lower-case contract and a quoted camelCase export; a snapshot keyed and compared on quoted camelCase columns; a timestamp snapshot whose `updated_at` is a `DATE`, so its validity columns are `DATE` too; a contracted snapshot declaring `DOUBLE` and `DATETIME` for columns listed as `FLOAT` and `TIMESTAMP_NTZ`; a cursor-window incremental model over far-apart fixture loads; a rolling-window microbatch model whose full refresh covers its `cursor_start` through the current day; a change log merged across two loads, checked against a full rebuild, a keyed cursor `delete_insert` copy of it whose rows move out of the window between loads, another keyed on an order reference that is NULL for one shipment and its merge copy, a cursor `delete_insert` copy of every version that `replace_key` replaces per shipment, another that `replace_key` replaces per order and shipment, where one shipment's order is NULL, an append copy of every version with an exclusive cursor, whose first build keeps the versions at the earliest load time, and a merge copy of every delivered update whose `DATE` cursor is read at second grain, so its bounds must not leave out the newest delivery day, read once from the source and once from a table built in the same run |
| Translation refusals | one model per construct that translation tools refuse or guard, most putting a construct refused only under strict checking before one refused by default, so a model shows both: `FLOAT` values through sums, averages, running totals, arrays, objects, `HASH`, `TO_CHAR` and `::NUMBER(38, 10)`; `VARIANT` dates, decimals and XML; `ARRAY_AGG` without `WITHIN GROUP`, sparse arrays and `ARRAY(NUMBER)` casts; `REDUCE`, `FILTER` and `TRANSFORM` lambdas; patterns and `REGEXP_REPLACE` replacements built from columns, and lazy patterns; `TRY_TO_DATE` with a format from a column; zoned literals, `CONVERT_TIMEZONE` from `CURRENT_TIMESTAMP`, `SEQ8`, `GENERATOR` with an expression `ROWCOUNT`; `PIVOT`, `ANY_VALUE`, `IGNORE NULLS` around `IFF`, unaliased columns read by Snowflake's name, `UNION` branches whose column is always NULL; `TO_NUMBER`, `TO_DECIMAL` and `TRY_BASE64_DECODE_BINARY`; an open (uncontracted) source `edge__supplier_notes`, the table function, read for one basket and after `LATERAL` for every basket, and the hook-created function. `rpt_edge_case_model_keys` and `rpt_edge_case_array_model_keys` read every model in the group, so a refusal there also refuses a downstream model |

Unit-test expectations in the edge-case area are captured on Snowflake under the `edge` target's
pinned session, rather than derived by hand; scenario expectations, and the assertions in tests
about ties, volatile values and values Snowflake does not compute exactly, are written by hand
from those captured values. `fct_edge_delivery_events` and `fct_edge_delivery_events_appended` are disabled: they emit rows outside the window they load, so a build fails with `R012`. `int_edge_delivery_status_order_merged` is disabled too: its later build merges a key that holds a NULL, so it fails with `R014`. See [RUNBOOK.md](RUNBOOK.md), step 7.

Benchmarks and core measurements leave the area out:

- `python benchmarks/duckshop/scripts/core_project.py <destination>` copies the project without
  it. The core-copy compile guard compares the copy's compiled files with a recorded checksum
  (`core_project.py --checksum`), so a change to the core project's compiled SQL fails the guard
  until the checksum is updated on purpose and noted for the benchmark;
- warehouse runs exclude it with `--exclude tag:edge_case "source:edge__*"`, and scenario runs
  with `--exclude edge_cases`;
- the construct census counts the core project unless given `--area edge` or `--area all`.

`uv run --script benchmarks/duckshop/scripts/duckdb_project.py <destination>` writes a DuckDB copy
of the core project for demonstrations: it compiles the core copy, translates each compiled model
with Polyglot and the rewrites in `duckdb_rewrites.py`, and leaves out tests, scenarios, custom
Rules and Snowflake-only hooks. `sqb build` in the copy loads the synthetic data and builds every
model on DuckDB, which an E2E test checks. It is not a benchmark workload.

Changes to the core project's compiled SQL, after which benchmark results are not comparable with
earlier ones:

- `int_cart_funnel`, `int_delivery_slot_utilisation` and `rpt_delivery_exceptions_monthly` give the
  same results on every run: added SKUs are sorted, the weekday average utilisation is an exact
  decimal sum over a count, the busiest slot of equally busy ones is the earliest, and the top
  exception code of equally frequent ones is the first in alphabetical order.
- The mocks of `stg_wishlist_items`, `stg_purchase_order_lines` and `int_loyalty_tier_changes` in
  three unit tests list their columns in the models' declared order, which unit-test planning
  requires for a `SELECT *` reader. Only compiled tests change; compiled models are the same, so
  model benchmarks stay comparable.

## Status

Last verified on Snowflake with SQLBuild 0.175.0 at `data_scale = "1"`:

| Step | Result |
|------|--------|
| `sqb load` | All 76 managed sources load |
| `sqb build` | Passes; one warn-severity audit (`orders_balance_to_payments`) reports findings |
| `sqb test` | 266 of 266 pass |
| `sqb scenario test` | 8 of 8 pass |

`sqb scenario test --run-on local`, run without Snowflake on the core and edge-case scenarios (13):
5 pass and 8 can't run locally. The scenarios that can't run locally are SQLQuack tool gaps
(`UNPIVOT`, `IS_DOUBLE`, three guards), two constructs to rewrite (`TO_VARCHAR` and
`PERCENTILE_CONT` over types SQLQuack does not cover) and one known difference to allow
(`source_variant_json`).

The project no longer sets `QUOTED_IDENTIFIERS_IGNORE_CASE = true` on its connection. With SQLBuild
0.184.0, a core build without it passes with the same results as with it: every core model holds
the same rows, apart from the snapshots, which record build times, and three models whose results
vary from one run to the next (`int_cart_funnel`, `int_delivery_slot_utilisation` and
`rpt_delivery_exceptions_monthly`).

The edge-case area, verified on Snowflake with SQLBuild built after 0.185.0 on the `edge` target:

| Step | Result |
|------|--------|
| `sqb build --select tag:edge_case` | Passes; the disabled model is skipped |
| `sqb test --select tag:edge_case` | 62 of 62 pass; with SQLBuild 0.187.0, 185 of 185 pass |
| `sqb scenario test --select edge_cases` | 4 of 4 pass |
| Two-load replay of the delivery change log | The merged status equals the full rebuild after each load |

## Expected divergences

Nine models use constructs whose results depend on the engine or the session. They are tagged
`known_divergence` and say so in their descriptions, so translation and replay tools can report
them as expected differences or refusals instead of errors:

| Construct | Models |
|-----------|--------|
| `HASH` | `int_customer_identity`, `dim_customers`, `fct_web_sessions` |
| `TIMESTAMP_LTZ` | `stg_tickets`, `int_ticket_first_response`, `rpt_customer_order_lookup` |
| `CURRENT_TIMESTAMP()` | `int_promotion_performance`, `int_ticket_sla_breaches`, `rpt_customer_order_lookup` |

In the edge-case area, `int_edge_zoned_texts` (`TIMESTAMP_LTZ`) and `int_edge_ticket_tokens`
(volatile Python functions, whose values change on every run) carry the tag too.

## Known limitations

These SQLBuild limitations shape parts of the project; each workaround is a reviewed exception or
noted here:

- Snowflake does not support concurrent microbatch `delete_insert` batches (`P001`), so
  `int_web_sessions` runs its batches one at a time.
- Self-managed loaders always report `rows=0`, since SQLBuild does not see the rows they insert.
- Compilation accepts SQL that Snowflake rejects: `CONNECT_BY_ISLEAF`, which Snowflake does not
  have, and a CTE whose body is a bare `VALUES` list. `int_category_paths` finds leaf categories
  with a join instead, and test case tables use `SELECT ... FROM VALUES ... AS v(...)`.
- On Snowflake, a model that names a column in quoted mixed case, such as `"unitPrice"`, loses the
  static types of the columns it reads from a CTE through a table alias (`FROM listings AS l`), so
  `rpt_edge_partner_listing_export` declares only the name and audits of `"listingId"`, without
  types.
- `SQLCLEAN018` can only take proof from single-column keys. Append-only feeds redeliver rows, so
  their id is unique only together with `_loaded_at` (the `unique_per_delivery` audit), and the
  staging models that keep the latest delivery carry reviewed exceptions.
- SQLBuild 0.186.2 reports errors on some valid Snowflake SQL, so the edge-case area cannot hold
  these shapes until compilation accepts them: a reference to an alias defined later in the same
  `SELECT` or to an enclosing `SELECT`'s alias from a correlated subquery, a qualified positional
  column (`o.$2`), a `MATCH_RECOGNIZE` alias used as a qualifier, `ARRAY_UNIQUE_AGG`,
  `BITOR_AGG`, `BITXOR_AGG` and `MINHASH` under `GROUP BY`, the unqualified key of a
  `NATURAL JOIN`, a timestamp compared with a text column, implicit text and number arguments to
  `LPAD`, `REPEAT`, `REVERSE`, `LN` and `EXP`, a `DATE` plus a cast `NUMBER`, `::BYTEINT`, `GROUP BY`
  expressions that differ only in case, an outer aggregate inside a subquery and a `WHERE` over a
  number. `DATEADD` on a `TIME(3)` is typed `TIME(3)`, where Snowflake returns `TIME(9)`, so
  `int_edge_clock_arithmetic` casts those results and records Snowflake's type as text.
- Some shapes need objects DuckShop does not define: fully qualified `schema.table.column` names
  (model SQL has no intrinsic for its own schema, and unit tests replace references with CTEs),
  `METADATA$` columns of a stream or `CHANGES` clause, and sequence `NEXTVAL`. SQLBuild's `@udf`
  has no option for `STRICT` (`RETURNS NULL ON NULL INPUT`), so no function declares it.
- Snowflake rejects some shapes, so the edge-case area leaves them out: a window frame without
  `ORDER BY` (such as a running `COUNT_IF`), `CONVERT_TIMEZONE` with a lower-case `'utc'`, and a
  scalar subquery inside a `CONNECT BY` query (an internal error). `MAX` over `SYSTEM$TYPEOF`
  values that are then joined on also fails with an internal error, so `int_edge_null_arithmetic`
  reads one row's type instead.
- Snowflake answers some shapes in ways worth knowing, and the captured expectations record them:
  `SYSTEM$TYPEOF(COUNT(x))` does not make a query aggregate; in a `CONNECT BY` query that joins
  another relation, a column named `level` reads as the walk depth even when qualified, and
  `CONNECT_BY_ROOT` returns the row's own value; `COUNT` of a `VARIANT` skips JSON null; `MODE` of
  a number over no rows can return 0; `MEDIAN` above scale 12 is not exact and differs between
  plans; `JOIN ... USING` types the qualified keys of an inner join as the narrower side's type.
- SQLBuild 0.186.2 reads the type of a Snowflake source column declared with a precision, such as
  `TIME(3)` or `TIMESTAMP_NTZ(3)`, without it, and stops the build with a contract mismatch. The
  `edge__date_texts` columns are declared without a precision and cast in `stg_edge_date_texts`.

## Compile

Compiling needs no warehouse connection:

```bash
cd benchmarks/duckshop/project
sqb compile
sqb format --check
```

CI compiles a copy of the project with the SQLBuild built from the same pull request and fails on
any error or warning (`tests/e2e/src/sqlbuild/cli/commands/main/compile/test_duckshop_benchmark_compile.py`).

`sqlbuild_project.toml` holds placeholder connection values only. To run against a warehouse, copy
`sqlbuild_local.toml.example` to `sqlbuild_local.toml` (gitignored) and fill in your own details.

## Construct census

After compiling, measure how often each construct family occurs, per layer:

```bash
python benchmarks/duckshop/scripts/census.py
```
