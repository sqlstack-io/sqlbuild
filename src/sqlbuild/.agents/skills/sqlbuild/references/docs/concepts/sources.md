<!-- generated-by: sqlbuild skills -->

# Sources

> Declare external data inputs for your pipeline.

Online: https://sqlbuild.com/docs/concepts/sources/

## Contents

- Table sources
- Expression sources
- Source audits
- Type enforcement
- Managed sources (loaders)
- Loads
- Source freshness
- Config reference
- YAML that SQLBuild reads

Sources declare external data that your models depend on. They are defined in `.yml` or `.yaml` files under `sql/sources/` in your project directory, directly or in folders at any depth, such as `sql/sources/shop/orders.yml`. Source and load names are project-wide, so a name declared in two files fails as a duplicate wherever the files sit.

## Table sources

Point at an existing table or view in your warehouse:

```yaml
sources:
  - name: raw_events
    description: Events
    database: analytics
    schema: raw
    table: events
```

Reference it in models with `__source("raw_events")`.

## Expression sources

Define source data inline as a SQL expression. No external tables or setup scripts needed:

```yaml
sources:
  - name: raw__customers
    description: Customers
    expression: |
      SELECT * FROM (VALUES
        (1, 'Leslie', 'Knope', 'leslie@pawnee.gov', TIMESTAMP '2026-01-15 09:00:00'),
        (2, 'Ron', 'Swanson', 'ron@pawnee.gov', TIMESTAMP '2026-02-01 08:00:00')
      ) AS raw__customers(id, first_name, last_name, email, created_at)
```

Expression sources are resolved at compile time. They're the escape hatch for anything the framework doesn't natively model: external tables, warehouse-specific syntax, function calls, or any other relation type that doesn't fit a standard table reference.

An inline source expression uses macros, constants, and enums available from its source definition
under `sql/sources/`. Declarations limited to one source folder are not available in sibling folders.
See [How Visibility Works](declaration-scopes/visibility.md).

## Source audits

Sources support the same audit system as models. Audits attached to sources run before any dependent model is built:

```yaml
sources:
  - name: raw_orders
    description: Orders
    columns:
      - name: id
        audits:
          - not_null
          - unique
    audits:
      - expression_is_true:
          name: no future orders
          expression: "ordered_at <= CURRENT_TIMESTAMP"
```

If a source audit with `error` severity fails, all downstream models that depend on that source are blocked.

A source's audits run before the first model in the build that reads it. A source no selected model
reads is audited at the end of the build only when loading is off (`--no-load` or
`auto_load_sources = false`) or when the source is selected by name, such as
`sqb build --select raw_orders`; otherwise its audits do not run.

A source audit may also read other resources; SQLBuild builds them first. See
[Audits that read other resources](audits.md#audits-that-read-other-resources).

## Type enforcement

Type enforcement is implicit for sources. If any column declares a `type`, SQLBuild activates source type enforcement, casts that column during source resolution, and uses declared types for schema-change detection:

```yaml
sources:
  - name: raw__customers
    description: Customers
    expression: |
      SELECT 1 AS id, 'Leslie' AS first_name, 'Knope' AS last_name
    columns:
      - name: id
        type: INTEGER
      - name: first_name
      - name: last_name
```

In this example, only `id` has a type declared, so only `id` is cast. Columns without a `type` are passed through unchanged.

For expression sources, SQLBuild probes the expression's output columns and builds a projection that casts typed columns while preserving the rest. For table sources, it uses warehouse metadata to validate that declared column names exist and applies casts accordingly.

You can explicitly set `type_enforcement: false` on a source to disable casting even when column types are declared.

## Managed sources (loaders)

Sources can be loaded by Python functions instead of pointing at existing tables or inline expressions. Set `managed: true` to bind a source to the `@loader` function **of the same name**, and SQLBuild will call it to populate the source table:

```yaml
sources:
  - name: raw_customers
    description: Customers
    managed: true
    columns:
      - name: id
        type: BIGINT
      - name: name
        type: VARCHAR
```

How the rows are written, such as `write_strategy`, `cursor_column` and `unique_key`, is set on the
`@loader` as SQLLoad's table options, not in the sources file (see
[Write strategies](python-nodes/loaders.md#write-strategies)).

Managed sources support SQLLoad's write strategies (`replace`, `append`, `delete_insert`, `merge`), cursor-based loading, and concurrent execution.

See [Loaders](python-nodes/loaders.md) for the full guide on writing loader functions, write strategies, the loader context API, and auto-load behavior during builds.

## Loads

A sources file declares a **load**: a SQLLoad source that fills the SQLBuild sources named after
it. In SQLBuild terms, a SQLLoad source is a load and each of its tables is a source. The `load:`
mapping takes SQLLoad's source keys, checked by SQLLoad itself, with `name` naming the load
([`loads:`](loading-data.md#several-loads-in-one-file) lists several):

```yaml
load:
  name: shop
  kind: postgres
  connection: shop_db
  include: [public.*]
  write_strategy: merge
  tables:
    public.orders:
      unique_key: id
sources:
  - name: shop__orders
    description: Orders from the shop database
    columns:
      - name: id
        type: BIGINT
```

The load reads a [source connection](project-configuration.md#warehouse-and-source-connections),
a `[connections.<name>]` entry with a `kind`. Its tables land in the target's database, in the
first schema of:

1. the load's own `destination_schema`
2. the target's `loader_schema`
3. the target's `schema`

This is the order SQLLoad uses, and the sources the load fills read the same schema, on the
target [`defer_sources_to`](python-nodes/loaders.md#source-deferral) names if set.

**Sources it fills.** A load names each destination table as SQLLoad does: `{load}__{table}` by
default, the `name` a table sets under `load.tables`, or a files load's literal `table_name`. The
source that reads a destination table is filled by the load: the source of the same name, or one
whose `table:` names it. In a `load:` file, a source that sets `table:` and no `database`, `schema`
or `expression` reads a table of the load. Listing the source adds a description, column types,
audits, freshness and contracts. A source the load fills can't set `database`, `schema`,
`expression`, `managed` or a loading setting such as `write_strategy`; those belong to the load. Column types are declared on the sources, not under `load.tables`, and SQLLoad
uses them as the table's pinned types. Models read a logical array such as `array(float)` as the
type SQLLoad creates; on Snowflake, pin `native("ARRAY(FLOAT)")` for a structured array. A source's
[`on_schema_change`](python-nodes/loaders.md#schema-changes) goes to its table the same
way, and the load's `tables` can't set it for that table too.

```yaml
load:
  name: shop
  kind: postgres
  connection: shop_db
  include: [public.entry_state, public.orders]
  tables:
    public.entry_state:
      name: entry_state
sources:
  - name: entry_state
  - name: orders
    table: shop__orders
```

A model may read a table of the load without listing it: `__source("shop__customers")` or
`__source("entry_state")` makes the source, filled by `shop`. Compiling never connects to the
load's connection, and fails when:

- a source reads a table the load doesn't load into: with a literal `include`, any table it
  doesn't include; with a pattern, a table neither named under `load.tables` nor `{load}__...`
- a table named under `load.tables` has no source reading it

With a pattern or a `table_name` template, the plan checks the rest once SQLLoad has listed the
tables, and fails with `S304`.

**Loading into an existing table.** A load or loader writing a table another tool created keeps
that table's names: rows land in its columns under their stored spellings, and only new columns
take the load's naming. The table and its columns are found by the warehouse's own rules for
names, and a source's `table:` reads the same table:

| Warehouse | `raw_scores` loads into and reads |
| --- | --- |
| DuckDB, MotherDuck | the table of that name in any case, such as `RAW_SCORES` |
| Snowflake | `RAW_SCORES`, as an unquoted name resolves |
| Postgres | `raw_scores`, as an unquoted name resolves |
| Databricks | `raw_scores`, as table names are stored in lower case |
| BigQuery, ClickHouse | the table of exactly that name |

Name a managed source and its `@loader` with the lower-case spelling of such a table: a source
named `order_totals` loads into an existing `ORDER_TOTALS` on DuckDB and Snowflake, and one named
`ORDER_TOTALS` fails `D016`, whose help gives the lower-case spelling. Declare a source column as
the warehouse stores it, such as `name: "X_RETURN_RATE:MEAN"` on Snowflake, where
`x_return_rate:mean` is a different column. A model reading a stored name the source declares in
another spelling fails `B002`, which names both spellings.

- Two load columns that differ only in case (`Score` and `SCORE`) and meet a column the table
  already has fail `plan`, naming both, with or without `--reload`; give one of them a name of its
  own. Columns an earlier load numbered are numbered afresh by `--reload`.
- An existing table with several spellings of the load's table name that differ only in case fails
  `plan`, naming them.
- A `files` load with `write_strategy: append` into a table without SQLLoad's
  `_sqlload_source_file` column can't tell which files are loaded, so it fails. Run it once with
  `--reload`, which rebuilds the table with that column.

**Planning and building.** A load is one node in the graph, upstream of the sources it fills.
`sqb plan` shows SQLLoad's plan of each load it runs, the routes, column types and write
strategies `sqlload plan` prints, and `sqb build` runs each load before the models that read its
tables, through the target's own warehouse connection:

- selecting the load, with `load:shop`, `kind:load` or `+` expansion, loads every table it includes
- selecting sources it fills, or models that read them when sources load automatically, loads only
  those tables

On Snowflake, a files load under a stage the connection names in `load_method` runs as Snowflake's
`COPY`; see [Files Snowflake reads in place](loading-data.md#files-snowflake-reads-in-place).

**Running after other nodes.** `depends_on` lists what a load runs after, each entry `kind:name`
with kind `model`, `source`, `seed`, `load`, `asset`, `loader`, `job` or `tag`:

```yaml
load:
  name: shop
  kind: files
  connection: landing
  path: orders/
  depends_on: [asset:export_orders, model:prep]
```

A `job:` or `tag:` entry runs the load after every node of the job or tag. Each entry must name at
least one node, or compiling fails at its line. `depends_on` only orders the build: it doesn't
change what the load loads, and editing it doesn't make the load a `--changed` node.

An asset or loader a load depends on runs before the SQL, so the load reads what it writes. One reading SQL is a [warehouse round trip](python-nodes/overview.md#warehouse-round-trips): compiling fails unless `allow_warehouse_round_trips` is set, and the build then runs that SQL, the Python, the load and its readers in order; `sqb plan` lists the load's files only once that Python has run, so its folder can start empty.
`load:shop` selects the load alone, `+load:shop` adds what it runs after, and `asset:export_orders+` reaches the load and what reads it.

**When it fails.** A failed asset or loader skips the load and the models reading its tables. A
failed table skips only the models reading it, which name the load as what failed. The load then
ends failed, stopping a `--fail-fast` build. Its node result records each table's rows and changes.

**Moving from `sqlload.toml`.** Each `[sources.<name>]` block moves into a sources file's `load:`
mapping with the same keys, `name: <name>` added, and each `[sources.<name>.tables."<table>"]`
block into `load.tables`. Move `columns` from the tables onto the sources the load fills. The
connections move into `[connections.<name>]` unchanged, `${ENV:NAME}` references included; the
target's `loader_schema` takes the place of the SQLLoad target's.

Loads write to DuckDB, MotherDuck, Postgres, Snowflake, Databricks, BigQuery and ClickHouse
warehouses. A project on SQLite, SQL Server or a custom adapter can't declare one. On Databricks,
loads stage their files in the connection's [`volume`](adapters/databricks.md).

## Source freshness

Source freshness lets SQLBuild observe whether a source's data changed between runs. This feeds into
[planning and change detection](planning.md): changed observations propagate to downstream
models and can alter their planned action.

Configure freshness per source with a `freshness:` block:

```yaml
sources:
  - name: raw_events
    description: Events
    schema: raw
    table: events
    freshness:
      strategy: column
      column: updated_at
      type: timestamp
      lag_tolerance: 15m
```

When the column is declared with a type under `columns:`, `strategy` and `type` can be left out:

```yaml
sources:
  - name: raw_events
    schema: raw
    table: events
    columns:
      - name: updated_at
        type: timestamp
    freshness:
      column: updated_at   # strategy column, type timestamp
      lag_tolerance: 15m
```

### Strategies

| Strategy | Description | Required fields |
|----------|-------------|-----------------|
| `adapter` | Uses warehouse metadata (e.g. Snowflake `LAST_ALTERED`). No query against the source table. | None |
| `column` | Reads `MAX(column)` from the source table. | `column`, `type` (inferred from a typed column declaration) |
| `sql` | Runs a custom query that returns a single scalar value. | `query`, `type` |

`strategy` is optional. Without it, SQLBuild infers the strategy from the keys you set: `column`
means `column`, `query` means `sql`, and neither means `adapter` (so `freshness: {}` observes
warehouse metadata). Setting both `column` and `query` without a `strategy` is an error, as is
setting `type` or `filter` without either. An explicit `strategy` must agree with the keys present.

#### adapter

```yaml
freshness:
  strategy: adapter
```

Uses adapter-level table metadata. Supported on Snowflake, BigQuery, Databricks, PostgreSQL, DuckDB, and SQL Server. Does not support `type`, `column`, or `query`.

#### column

```yaml
freshness:
  strategy: column
  column: updated_at
  type: timestamp
```

Queries `MAX(column)` from the source table. The column must be a plain column name (no expressions; use `sql` strategy for those). Requires `type`, unless the source declares the column with a type that SQLBuild can map (see [Type](#type)).

#### sql

```yaml
freshness:
  strategy: sql
  query: "SELECT MAX(version_id) FROM raw.events"
  type: integer
```

Runs an arbitrary SQL query that returns a single scalar. Requires `type`. Does not support `column`.

### Type

The `type` field declares the value kind for comparison:

| Type | Description |
|------|-------------|
| `timestamp` | Datetime value. Supports `lag_tolerance`. |
| `integer` | Integer value. Change detected by exact comparison. |
| `string` | String value. Change detected by exact comparison. |

For the `column` strategy, SQLBuild takes `type` from the column's declared type in the source's
`columns:` when it can map it:

| Declared column type | Freshness `type` |
|----------------------|------------------|
| `TIMESTAMP`, `TIMESTAMP_NTZ`, `TIMESTAMP_LTZ`, `TIMESTAMP_TZ`, `TIMESTAMPTZ`, `TIMESTAMP WITH TIME ZONE`, `DATETIME`, `DATETIME2`, `DATETIMEOFFSET`, `SMALLDATETIME` | `timestamp` |
| `INTEGER`, `INT`, `BIGINT`, `SMALLINT`, `TINYINT`, `INT2`, `INT4`, `INT8`, `INT64` | `integer` |
| `VARCHAR`, `STRING`, `TEXT`, `CHAR`, `CHARACTER`, `CHARACTER VARYING`, `NCHAR`, `NVARCHAR` | `string` |

Matching ignores case and length or precision arguments. Any other declared type, such as
`DATE` or `NUMBER(38,0)`, needs an explicit `type`; a column declared with an unmapped type and no
`type` is an error. An explicit `type` that contradicts a mapped declared type is also an error.

### Lag tolerance

`lag_tolerance` is optional and only valid with `type: timestamp`. It declares how much the observed timestamp can drift from the previous observation before being treated as a change:

```yaml
freshness:
  strategy: column
  column: updated_at
  type: timestamp
  lag_tolerance: 2h
```

Accepts positive durations: `15m` (minutes), `2h` (hours), `1d` (days). If the current observation is within the tolerance of the previous one, the source is treated as unchanged.

### Auto-observation

A table source without a `freshness:` block is observed with the `adapter` strategy when the adapter
supports it, unless it is managed. See [Source freshness](planning/source-freshness.md)
for how observations feed into plans, and [`sqb freshness`](../cli/freshness.md) to observe sources
without building.

### Freshness config reference

| Field | Description |
|-------|-------------|
| `strategy` | Observation strategy: `adapter`, `column`, or `sql` |
| `type` | Value kind: `timestamp`, `integer`, or `string` |
| `column` | Column name for `column` strategy |
| `query` | SQL query for `sql` strategy |
| `lag_tolerance` | Duration tolerance for timestamp comparisons (e.g. `15m`, `2h`, `1d`). Only valid with `type: timestamp`. |
| `filter` | Row filter for the `column` strategy |
| `age_policy` | `warn_after` and `error_after` durations |

## Config reference

| Field | Description |
|-------|-------------|
| `name` | Source name, used in `__source("name")` references |
| `database` | Target database (optional) |
| `schema` | Physical source schema (optional). For managed sources, overrides target `loader_schema`; otherwise managed loaders fall back to `loader_schema`, then target `schema`. |
| `table` | Target table name (defaults to `name` if omitted) |
| `expression` | Inline SQL expression (alternative to table reference) |
| `final` | ClickHouse only. Set to `true` to read the source with `FINAL`, so a `ReplacingMergeTree` table returns one row per key (see [ClickHouse](adapters/clickhouse.md#reading-replacingmergetree-sources)). Other adapters reject it with `A010`. |
| `managed` | Set to `true` to bind the source to the `@loader` function of the same name (see [Loaders](python-nodes/loaders.md)) |
| `freshness` | Source freshness observation config (see [Source freshness](#source-freshness)) |
| `description` | Required human-readable description ([Descriptions](models/configuration.md#descriptions)) |
| `type_enforcement` | Override implicit type enforcement (`true`/`false`). Defaults to `true` when any column declares a type. |
| `contract` | `enforced` or `none`. When enforced, downstream models validate configured column references against source columns. |
| `on_schema_change` | A source a load or `@loader` fills: `append_new_columns` (default), `ignore` or `fail` (see [Schema changes](python-nodes/loaders.md#schema-changes)) |
| `columns` | Column declarations with `name`, `type`, `nullable`, `description`, `meta`, and `audits` |
| `audits` | Source-level audits |
| `meta` | Free-form metadata mapping |

A source can't set `write_strategy`, `cursor_column`, `unique_key` or `load_batch_size`: a managed
source's `@loader` sets how it loads, and a load-filled source's load does. Compile stops with
`D006`, naming what to use instead.

A sources file contains only `sources`. Unknown keys in a sources file, a source, a source column,
`freshness`, or `freshness.age_policy` fail discovery with `D006`, naming the key and suggesting the
nearest supported key.

## YAML that SQLBuild reads

Sources files, seed declarations and `schema.yml` files are YAML 1.2, read with the core schema,
plus merge keys (`<<`). Files must be UTF-8 and hold one document.

Plain values are typed by the core schema:

- `true` and `false` (also capitalized or uppercase) are booleans; `yes`, `no`, `on` and `off` are
  text
- `null`, `~` and an empty value are null
- decimal integers, `0o` octal and `0x` hexadecimal are integers; `017` is 17
- decimals with an optional exponent, `.inf` and `.nan` are floats
- everything else, including dates and timestamps, is text

Quote a value to keep it as text, for example `'2024-01-31'` or `'on'`.

Invalid YAML, unsupported custom tags (such as `!!set`), and recursive or oversized aliases fail
discovery with `D006` (sources) or `D005` (seed declarations and `schema.yml`), naming the file,
line, and column.
