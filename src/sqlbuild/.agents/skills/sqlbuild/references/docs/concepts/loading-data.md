<!-- generated-by: sqlbuild skills -->

# Loading Data

> Choose how data gets into your warehouse: a load, a Python loader, or a loader that writes its own table.

Online: https://sqlbuild.com/docs/concepts/loading-data/

## Contents

- A load: SQLLoad reads the source
- Files Snowflake reads in place
- A Python loader
- A loader that writes its own table
- Limitations

SQLBuild fills sources in three ways: a `load:` reads a system SQLLoad supports, a `@loader` returns
or yields rows from Python, and a self-managed loader writes its table with its own SQL. Pick the
first one that can read your data; each later route gives you more control and more to maintain.

| Your data | Route | Rows pass through SQLBuild's worker |
| --- | --- | --- |
| Files in S3 under a Snowflake external stage | [`load:`](#files-snowflake-reads-in-place) with the connection's `load_method` | No: Snowflake `COPY`s them from the stage |
| Files, a database table, Google Sheets, an HTTP API SQLLoad reads | [`load:`](#a-load-sqlload-reads-the-source) | Yes, in batches |
| An API or library only Python can call | [`@loader`](#a-python-loader) that yields batches | Yes, one batch at a time |
| Anything your warehouse loads with its own SQL | [Self-managed loader](#a-loader-that-writes-its-own-table) | No |

Every route writes through the target's warehouse connection, and `sqb plan` shows what each load
will do before `sqb build` runs it.

## A load: SQLLoad reads the source

Declare a `load:` in a sources file with SQLLoad's source keys. SQLBuild runs it before the models
that read its tables:

```yaml
# sql/sources/shop.yml
load:
  name: shop
  kind: postgres
  connection: shop_db
  include: [public.orders]
  write_strategy: merge
  tables:
    public.orders:
      unique_key: id
sources:
  - name: shop__orders
    description: Orders from the shop database
```

SQLLoad reads the rows in batches, so memory stays flat however large the table is. See
[Loads](sources.md#loads) for how a load names its tables and when it runs, and
[SQLLoad's sources](https://sqlload.io/docs/sources/) for each kind's keys.

## Files Snowflake reads in place

On Snowflake, files in S3 can load without passing through SQLBuild at all. Name an existing
external stage over the bucket in the Snowflake connection's `load_method`:

```toml
# sqlbuild_project.toml
[connections.warehouse]
account = "my_org-my_account"
user = "loader"
private_key_path = "~/.ssh/snowflake_loader.p8"
load_method = { type = "external_stage", url = "s3://orders-lake/", name = "RAW_DB.LANDING.ORDERS_LAKE" }

[connections.lake]
kind = "s3"
bucket = "orders-lake"
region = "eu-west-1"
```

```yaml
# sql/sources/lake.yml
load:
  name: lake
  kind: files
  connection: lake
  path: orders/
  format: parquet
  write_strategy: append
sources:
  - name: lake__orders
    description: Orders exported to the lake
```

`sqb plan` checks the stage through the target's session and shows the route under the table:

```text
└── ORDERS   append   12 new of 40 files
    └── route  Snowflake COPYs directly from s3://orders-lake/orders/ (nothing through the loader)
```

`sqb build` then runs Snowflake's `COPY INTO` from the stage. SQLBuild still lists the files to
find new ones, and reads them to work out their columns.

- The stage must exist, and the target's role must be able to see it. A missing or unusable stage
  fails the plan; the load never falls back to reading the files itself.
- Every `load:` on the connection checks the stage, even one that reads no files, such as a
  Postgres load, and fails when it can't use it. `@loader`s don't check it.
- To let SQLLoad create and manage the stage instead, give `load_method` a `storage_integration`
  in place of `name`. SQLLoad creates `_SQLLOAD_STAGE` in the loader schema with the target's role.
- S3 files Snowflake would read itself that no external stage covers, including files outside
  the stage's `url`, fail the plan. To load them anyway, add `copy_to_internal_stage = true` to the
  `load:`. SQLLoad then downloads the files unchanged and PUTs them to the user stage `@~`, which is
  much slower. Files SQLLoad has to read, such as xlsx, xml or ZIP files, or a table with checks or
  masked columns, still load through SQLLoad.
- A table with masked columns or checks loads through SQLLoad, which has to see its rows; the plan
  says why.
- `load_method` is Snowflake's only. On any other warehouse the load fails.

See [SQLLoad's Snowflake target](https://sqlload.io/docs/targets/snowflake/) for the stage's
grants.

## A Python loader

Write a `@loader` when only Python can read the data. Yield batches so memory stays flat; a loader
that returns one list holds every row in memory before SQLLoad writes any:

```python
@loader(write_strategy="append", cursor_column="updated_at")
def raw_orders(ctx):
    """Orders from the order API, a page at a time."""
    for page in fetch_order_pages(since=ctx.cursor_value):
        yield page
```

See [Loaders](python-nodes/loaders.md) for write strategies, saved state and
`ctx.http()`, which pages an HTTP API through SQLLoad without any Python paging code. A loader is one of
the [Python nodes](python-nodes/overview.md), which run in the same build as your SQL.

## A loader that writes its own table

A [self-managed loader](python-nodes/loaders.md#self-managed-loaders) returns `None`
and runs its own SQL, such as Snowflake's `COPY INTO` from a stage SQLBuild doesn't know about:

```python
@loader
def raw_payments(ctx):
    """Payments exported to the finance stage."""
    ctx.execute_sql(
        f"COPY INTO {ctx.destination} FROM @RAW_DB.LANDING.PAYMENTS "
        "FILE_FORMAT = (TYPE = PARQUET) MATCH_BY_COLUMN_NAME = CASE_INSENSITIVE"
    )
```

You own the table's shape, which files it has loaded and how it recovers from a failed run.
SQLLoad's write strategies, cursors and state aren't available.

## Limitations

- A load writes to DuckDB, MotherDuck, Postgres, Snowflake, BigQuery and ClickHouse; see
  [Loads](sources.md#loads).
- Only Snowflake reads files in place under SQLBuild.
