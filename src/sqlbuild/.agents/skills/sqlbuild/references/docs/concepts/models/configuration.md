<!-- generated-by: sqlbuild skills -->

# Configuration

> MODEL() header fields and SQL-analysis controls.

Online: https://sqlbuild.com/docs/concepts/models/configuration/

## Contents

- Common fields
- Descriptions
- Header strings
- SQL analysis
- Table fields
- Table layout
- Incremental fields
- Snapshot fields
- Custom materialization fields
- Diff fields
- Execution time limit

Every `MODEL()` key must be one of the fields on this page. Any other key fails compilation with
`D002`, naming the key and its file and line and suggesting the nearest supported key. SQL comments
(`-- ...` and `/* ... */`) inside a header are ignored:

```text
error[D002]: MODEL() in 'sql/models/fct_orders.sql:3' has unsupported keys: descripton
  = help: did you mean 'description'?
```

`[defaults]` and `[path_defaults.*]` in `sqlbuild_project.toml` reject unknown keys in the same way
with `D001`. Values that a custom materialization reads belong inside its `config (...)` block,
which accepts any keys.

## Common fields

| Field | Description |
|-------|-------------|
| `materialized` | `view`, `table`, `incremental`, `snapshot`, `dynamic`, or a custom materialization name; see [Materializations](materializations.md) |
| `tags` | Tags used by selectors |
| `critical` | `true` marks the model as critical, so [`sqb review`](../../cli/review.md) builds and compares it whenever something upstream of it changes (default `false`) |
| `description` | Required human-readable model description; see [Descriptions](#descriptions) |
| `columns` | Model-local column declarations, inherited-column audit augmentation, or column renames with `migrate_from` (incremental and snapshot models; see [Column migrations](column-migrations.md)). On a table or view model that declares its own `migrate_from`, a column `migrate_from` only names the old column in the [compatibility view](migrations.md#old-names) |
| `model_schema` | Reusable column schema name |
| `audits` | Model-level audit instances |
| `enums` | Model-local enum declarations; names must begin with `_` |
| `constants` | Model-local scalar, list, set, or object constants; names must begin with `_`. Use `constant(...)` for an explicit decimal type or collection rendering override. |
| `schema` | Destination warehouse schema override |
| `database` | Destination database override |
| `alias` | Destination relation-name override; see [Quoting an alias](../resource-identities.md#quoting-an-alias) |
| `pre_hooks` | Ordered `inline_sql(...)`, `sql("name", ...)`, or `python("name", ...)` hooks before materialization |
| `post_hooks` | Ordered `inline_sql(...)`, `sql("name", ...)`, or `python("name", ...)` hooks after materialization |
| `enabled` | Set to `false` to disable the model |
| `contract` | `none` for an open statically checked declaration, or `enforced` for an exact declaration |
| `sql_analysis` | Per-model SQL-analysis override |
| `keys` | Composite primary and foreign keys, as `keys (primary [...], foreign [...])`; see [Declared keys](keys.md) |
| `semantic` | The model's dimensions, metrics and default time dimension; see [Semantic layer](../semantic-layer.md) |
| `dynamic_columns` | Named pivot column families with `pivot_column`, `value_column`, `aggregate`, `type`, and `name_pattern` |
| `audit_factories` | Audit factories that generate audit cases for this model; see [Audits](../audits.md) |
| `max_duration` | Time limit for one build attempt of this model, or `"disabled"`; see [Execution time limit](#execution-time-limit) |
| `warehouse` | Name of a warehouse of the build target, such as `'large'`, to build this model on; see [A model's own warehouse](../adapters/snowflake.md#a-models-own-warehouse) |
| `query_tag` | Your own text, such as `'finance'`, in the tag of every statement this model's build sends; see [Adding your own text to a build's tags](../observability.md#adding-your-own-text-to-a-builds-tags) |

## Descriptions

Every named resource must have a non-empty description. A missing description is a `P010` compile
error, so `sqb plan` and `sqb build` stop too. One compile reports every missing description, each
at the resource's declaration with the exact text to add:

```text
error[P010]: model 'orders_summary' has no description
  --> sql/models/marts/orders_summary.sql:1:1
  = help: to describe model 'orders_summary', add this to the MODEL header in sql/models/marts/orders_summary.sql:
            MODEL (
              description "What one row of orders_summary represents",
              ...
            );
```

| Resource | Where the description goes |
|----------|----------------------------|
| Model | `MODEL (description "...")`, or the `description` of its `model_schema` |
| Scenario | `SCENARIO (description "...")` |
| Seed | `description:` on its entry in `sql/seeds/*.yml` |
| Source | `description:` on its entry in `sql/sources/*.yml` |
| SQL function or table function | `FUNCTION (description "...")` |
| Python UDF | `@udf(description="...")` or the function docstring |
| Named SQL hook | `HOOK (description "...")` |
| Python hook, asset, check | `description="..."` on the decorator or the function docstring |
| Loader | `@loader(description="...")` or the function docstring; a loader that feeds a declared source may instead rely on the source's YAML description |
| Provider | The provider class docstring |

A description may take at most `[format] max_description_lines` lines (default `10`) once wrapped
at the line width, the same limit `sqb format --check` applies to headers. A longer Python
description, from a decorator or a docstring, is a `P027` compile error at its declaration. A job,
job group, sensor or calendar with a longer description cannot publish.

A project migrated from another tool may set `require_descriptions = false` under `[settings]` in
`sqlbuild_project.toml` while its resources are still being described. Then a resource in the table
above without a description compiles and builds, `sqb format --check` no longer asks for one, and
builds write no warehouse comment for its relation. A description that is present must still be
non-empty. It is a project policy, so `sqlbuild_local.toml` can't set it.

SQL tests, audits, macros, enums, constants, materializations and event or output sinks do not need a
description. Adding or editing a description does not rebuild a model or redeploy a function (except
a Python UDF docstring, which is part of the deployed body). `sqb format --check` also fails when a
`MODEL`, `SCENARIO`, `FUNCTION` or `HOOK` header has no description (a `MODEL` header that uses
`model_schema` is left to compile), and `sqb format` moves a leading comment into an empty model
description.

### Warehouse comments

Builds write the descriptions of models, snapshots and seeds to the warehouse: the description
becomes the table or view comment and each column's description its column comment, where SQL
clients, catalogs and BI tools show them. There is nothing to declare. Sources are left alone,
because SQLBuild doesn't create them.

| When | What a build sends |
|------|--------------------|
| It creates or rebuilds the relation (tables, views and seeds on every build; an incremental, microbatch or snapshot model on its first build or a full refresh) | The comments, in the same step, before the relation is promoted |
| Only a description changed on a relation it keeps (incremental, microbatch, snapshot) | One comment update for that relation, with no rebuild |
| Nothing changed | Nothing; SQLBuild records what it last wrote with the model's state, so it reads nothing from the warehouse |

SQLBuild owns these comments: a comment set by hand on a relation it builds is replaced the next
time it writes that relation's comments. A description removed from the header clears its comment.
Under `sqb build --changed`, a description-only edit is not a change, so the comment updates the
next time that model runs.

Set `warehouse_comments = false` under `[settings]` in `sqlbuild_project.toml` to write no comments,
for teams whose catalog tool owns them. It is a project policy, so `sqlbuild_local.toml` can't set
it. Comments are written on DuckDB, MotherDuck, Postgres, Snowflake, BigQuery (as descriptions),
Databricks, ClickHouse and SQL Server (as `MS_Description` extended properties); SQLite writes
none. A column that the relation doesn't have gets no comment.

Writing a comment needs the right to alter the relation: ownership on Postgres and Snowflake,
`MODIFY` on Databricks, `bigquery.tables.update` on BigQuery, `ALTER MODIFY COMMENT` and
`ALTER COMMENT COLUMN` on ClickHouse and `ALTER` on SQL Server. A build that writes to an
incremental or snapshot table it can't alter fails that model when its comments change. Build as the
owner, or set `warehouse_comments = false`.

On Databricks, a table created from another can copy the comments of the columns it selects.
SQLBuild writes only the comments its descriptions name, so an undescribed column may keep one.

A description longer than the warehouse keeps as a comment is a `C263` compile error naming the
resource: on BigQuery, 16,384 characters for a table and 1,024 for a column; on SQL Server, 3,750
characters (UTF-16 code units) for either. Only adapters with a comment limit check lengths: a
DuckDB or Postgres project accepts any length, so a long description compiles there and fails
`C263` once the project moves to BigQuery or SQL Server. With
`warehouse_comments = false` there is no limit.

Comments go in the header, never in a layout block: a `comment` or `description` option or table
property in a `bigquery`, `snowflake` or `databricks` block is a compile error that points to the
header's `description`.

## Header strings

A quoted value in any SQLBuild header (`MODEL`, `SCENARIO`, `SCHEMA`, `FUNCTION`, `HOOK`, `MACRO`,
`TEST`, `AUDIT`, `ENUM`, `CONSTANT`) is written as `"..."` or `'...'`. Text that contains a double
quote goes between triple quotes, on one line or across several. Inside `"""..."""`, `"` and `'`
need no escaping:

```sql
MODEL (
  description """Matches "Miss" and "Mrs." titles, with or without a dot.""",
  ...
);
```

Quotes inside strings:

- A `"` inside a `"..."` string ends it, so it is an error. There is no `\"` escape and no `""`
  doubling; use `"""..."""` instead. `sqb format --fix` rewrites such a description for you.
- In a `"..."` string, a backslash is an ordinary character: `"Path C:\\temp"` stores both
  backslashes.
- In a `'...'` string, `\'` and `''` both stand for one `'`, as in `'it\'s'` and `'it''s'`.

```text
error[D002]: MODEL(...) in 'sql/models/customers.sql:2:34' contains invalid SQLBuild header syntax: a double quote ends this "..." string early; use """…""" for text containing double quotes
  = help: write the text between triple quotes, where quotes need no escaping: description """Matches "Miss"."""; sqb format --fix rewrites a description that escapes its quotes as \" or doubles them as ""
```

- A `"""..."""` string ends at the first three double quotes in a row. The text may end with a
  quote but can't contain three in a row.

### Folded descriptions

Descriptions are prose, so SQLBuild stores them folded: the same text gives the same description
whether it is written on one line or wrapped, and at any indentation.

- Text on one line is stored exactly as written.
- Otherwise the spaces at either end are dropped, a line break and the spaces around it become one
  space, and a blank line starts a new paragraph (stored as `\n\n`).

```sql
MODEL (
  description """
    Customers with a "woman's title" flag,
    one row each.

    Built from the raw seed.
  """,
);
```

stores `Customers with a "woman's title" flag, one row each.`, a paragraph break, and `Built from
the raw seed.`

These strings are folded prose:

| String | Where |
|--------|-------|
| `description` | The top level of every header. `MODEL`, `SCENARIO`, `SCHEMA`, `FUNCTION`, `HOOK` and `MACRO` headers take one; `AUDIT`, `ENUM`, `CONSTANT` and `TEST` headers reject the key |
| Column `description` | Entries of `columns (...)` in `MODEL` and `SCHEMA` headers |
| Audit `description` | The `description` option of an audit in `audits [...]` |
| Exception `reason` | `reason` of `[[rules.rule_exceptions]]`, `[[rules.graph_edge_exceptions]]`, `[[rules.rule_ignores]]`, `[[rules.select_star_allow]]` and `[[rules.threshold_overrides]]` in `sqlbuild_project.toml` |

Every other string means exactly what it says and keeps its text as written, line breaks
included: SQL such as audit `predicate` and `where_condition` arguments or `inline_sql(...)` hooks,
regular expressions such as `name_pattern`, literal values in `meta`, `constants`, `placeholders`
and audit arguments, and names and paths. In these strings a backslash still escapes the character
after it inside `"..."` and `'...'`; a `"""..."""` string takes its text exactly as written,
backslashes included. `sqb format` lays descriptions out in one canonical form; see
[Line width and descriptions](../../cli/format.md#line-width-and-descriptions).

## SQL analysis

SQL analysis has project, invocation, and model gates:

1. `settings.sql_analysis` must be enabled.
2. `--no-sql-analysis` must not be present.
3. `MODEL (sql_analysis false)` can disable analysis for that model. If omitted, the project setting
   is used.

A model cannot re-enable analysis when either broader gate disables it.

### Requiring SQL analysis

A project can stop opt-outs from hiding real findings:

```toml
# sqlbuild_project.toml
[settings]
require_sql_analysis = true   # default false
```

With this setting, `sql_analysis false` from a MODEL header or a `[path_defaults]` entry is accepted
only on a model whose SQL the parser cannot read: its query or one of its SQL hooks. On a model that
parses, compile reports a `P009`
error at the header key or `[path_defaults]` entry, with the findings the opt-out was hiding counted
by kind:

```text
error[P009]: `sql_analysis false` is not needed for model 'orders_summary'
  --> sql/models/marts/orders_summary.sql:4:3
  = note: sqlbuild_project.toml sets [settings] require_sql_analysis = true, which only allows `sql_analysis false` on SQL that SQLBuild cannot parse; this model parses successfully.
  = help: remove `sql_analysis false` and fix the findings it was hiding: 2 unknown columns, 1 type mismatch (run `sqb compile` to see them)
  = help: to allow `sql_analysis false` on any model, SQL test or audit, set this in sqlbuild_project.toml:
            [settings]
            require_sql_analysis = false
```

`TEST(...)` and `AUDIT(...)` headers (singular and generic audits) also accept
`sql_analysis false`, which skips compile-time SQL checks on that test or audit; the SQL still runs.
SQL tests of a model with `sql_analysis false`, and audits attached to it, are not analysed either.
`require_sql_analysis = true` applies the same rule to these headers: the opt-out is accepted only
when that test or audit SQL cannot be parsed, otherwise compile reports `P009` at the header key.

`[settings] sql_analysis = false` in `sqlbuild_local.toml` is then a `D001` error, and
`require_sql_analysis` itself can only be set in `sqlbuild_project.toml`. `--no-sql-analysis` still
turns analysis off for one run, including the checks on audits, SQL tests and SQL hooks.

When the parser reports a model's SQL as invalid, the `P001` error names the file, line, column and
token where the parser stopped. If the SQL is valid for your warehouse, it shows the exact MODEL
header entry (`sql_analysis false,`) and asks you to report the SQL so the parser can support it.

## Table fields

| Field | Description |
|-------|-------------|
| `table_type` | Snowflake table type: `permanent`, `transient`, or `inherit` |
| `time_travel_retention` | Managed time travel retention such as `7d`, `inherit`, or `disabled` |
| `bigquery`, `clickhouse`, `databricks`, `snowflake` | Table layout for one warehouse; see [Table layout](#table-layout) |

Table promotion mode is a project setting rather than a `MODEL()` field. Staged promotion is the default. Immediate promotion is incompatible with model type enforcement and exact contracts; see [Materializations](materializations.md#table).

## Table layout

Table and incremental models set partitioning, clustering and table options in a block named after
the warehouse. A target applies the block for its own warehouse and ignores the others, so one model
can carry a block for each warehouse it runs on:

```sql
MODEL (
  description 'One row per order.',
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_id],
  bigquery (partition_by 'DATE(ordered_at)', cluster_by [customer_id],
    options (partition_expiration_days 90)),
  snowflake (cluster_by ['to_date(ordered_at)', customer_id]),
  databricks (cluster_by [customer_id], table_properties (delta.enableChangeDataFeed true)),
  clickhouse (engine 'ReplacingMergeTree(version)', order_by [order_id]),
);
```

| Block | Fields |
|-------|--------|
| `bigquery` | `partition_by`: a column, or a call to `DATE`, `DATE_TRUNC`, `DATETIME_TRUNC`, `TIMESTAMP_TRUNC` or `RANGE_BUCKET`<br/>`cluster_by`: up to 4 columns<br/>`options`, with `partition_by`: `partition_expiration_days` (positive days) and `require_partition_filter`, which must be `false` because SQLBuild's merges and checks read the table without a partition filter |
| `clickhouse` | `engine`, `order_by`, `partition_by`, `primary_key`, `table_settings`; see [ClickHouse](../adapters/clickhouse.md#physical-layout) |
| `databricks` | `cluster_by` or `partition_by`: columns, not both<br/>`table_properties`: custom properties and Delta properties such as `delta.enableChangeDataFeed` |
| `snowflake` | `cluster_by`: columns or expressions<br/>`options`: `max_data_extension_time_in_days` (whole days) |
| `sqlserver` | `index`: `'clustered_columnstore'` (default), `'heap'`, or columns for a clustered rowstore index; see [SQL Server](../adapters/sqlserver.md#table-layout) |

Compile rejects a block on a view or other materialization, a field the warehouse doesn't have, and
a malformed value. Snapshots take only the `sqlserver` block. The error names the block and field, such as
`bigquery.cluster_by takes at most 4 columns`.

`sqb plan` lists the block each model applies under "Table layout", with the `TABLE_LAYOUT_BLOCKS`
note, for example `applies its snowflake (...) table layout; bigquery (...) is for another adapter
and not applied`.

The applied block is part of the model's version, so changing it is a config change:

- A table model is rebuilt with the new layout.
- An incremental model keeps its existing table and every row in it. Builds keep writing into it
  with the old layout, and `sqb plan` warns with `PHYSICAL_LAYOUT_PENDING`, naming each changed
  field such as `snowflake.cluster_by`. SQLBuild applies the new layout only when you run a full
  refresh (`sqb build <model> --full-refresh`), which rebuilds the table from the model's query:
  rows its sources no longer hold are not kept.
- Changing a block the target doesn't apply changes nothing for that target.

Details:

- Time travel retention belongs to `time_travel_retention`. A block that sets
  `data_retention_time_in_days`, `delta.logRetentionDuration` or `delta.deletedFileRetentionDuration`
  is rejected, and the error points to that field.
- On Databricks, `delta.columnMapping.mode` is rejected because SQLBuild sets it when a migration
  renames columns.
- On Databricks, a full refresh of an existing table writes it with `DEEP CLONE` from the rebuilt
  table, which keeps its layout. The table's history shows a `CLONE` operation, and the write copies
  every data file of the table.
- On BigQuery, a rebuild or full refresh that changes partitioning or clustering drops the table,
  because BigQuery can't change them in place. Staged promotion drops it once the rebuilt table is
  complete, also for a changed partition expiration, and copies the rebuilt table in its place, so
  queries in that moment find no table. Immediate promotion of a table model drops it first, so
  queries find no table until the rebuild completes, and a failed rebuild leaves none. Access
  granted on the table itself, labels and the table description set outside SQLBuild are not kept;
  grant access on the dataset instead, or grant it again after the rebuild.

## Incremental fields

| Field | Description |
|-------|-------------|
| `incremental_strategy` | `append`, `delete_insert`, or `merge` |
| `cursor` | Output column used to track incremental position |
| `cursor_type` | `timestamp` or `integer` |
| `cursor_grain` | Timestamp grain such as `second`, `hour`, or `day` |
| `cursor_format` | [Date or timestamp stored as text](../incremental.md#dates-stored-as-text), such as `%Y-%m-%d` |
| `cursor_start` | Lower cursor bound |
| `cursor_end` | Upper cursor bound |
| `cursor_start_max_ahead` | Largest distance a discovered automatic start may sit ahead of the invocation time, or `disabled` |
| `cursor_start_max_action` | `cap` or `error` when the start exceeds `cursor_start_max_ahead` |
| `cursor_future_max_distance` | Largest distance a discovered cursor watermark may sit in the future, or `disabled` |
| `cursor_future_action` | `cap` or `error` when a watermark exceeds `cursor_future_max_distance` |
| `cursor_start_warn_after` | With `cursor_start_max_action cap`, how far ahead a start may be and its cap still shows as a note, not a warning; at least `cursor_start_max_ahead`. Unset, every cap warns |
| `cursor_future_warn_after` | With `cursor_future_action cap`, how far in the future a watermark may be and its cap still shows as a note, not a warning; at least `cursor_future_max_distance`. Unset, every cap warns |
| `cursor_inputs` | Upstream names mapped to cursor columns |
| `unique_key` | Row identity. `merge` and `delete_insert` replace rows with a matching key; `append` and microbatch `delete_insert` use it only to match rows in diff and review |
| `replace_key` | `delete_insert` only: replaces every row whose `replace_key` values appear in the delta. Use it instead of `unique_key` when one key value covers several rows |
| `incremental_mode` | Set to `microbatch` for batched execution |
| `microbatch_strategy` | Required in microbatch mode: `watermark` or `rolling_window` |
| `cursor_watermark_mode` | Watermark strategy policy: `all` or `any` |
| `batch_size` | Timestamp duration string such as `1d` or `1h`; use a numeric string such as `"1000"` for an integer cursor |
| `batch_concurrency` | Concurrent batch workers; values above `1` require `delete_insert` and the project concurrency gate |
| `microbatch_limit` | Nested `max_batches` and `action` policy for watermark execution |
| `unaccounted_partition_policy` | Handling for microbatch partitions with no recorded completion: `synthesize`, `recover_empty`, or `recover_all` |
| `lookback` | Backward replay extension |
| `allow_partial_period` | `rolling_window` and `watermark`: `false` loads a period only after it ends; defaults to `true` |
| `append_cursor_inclusive` | Include (`true`, default) or exclude (`false`) the current append-cursor boundary |
| `merge_exclude_columns` | Columns left unchanged by matched-row merge updates |
| `newest_by` | Merge or keyed `delete_insert`: the columns whose highest values pick a repeated key's row ([Repeated keys](../repeated-keys.md)) |
| `on_duplicate_keys` | `fail` (default): a repeated key fails the run with `R018` |
| `full_refresh` | Optional model execution override: `false` always runs incrementally, `true` always full-refreshes, and omission follows the command |
| `on_schema_change` | `append_new_columns`, `sync_all_columns`, `ignore`, or `fail` |
| `replay_on_change` | `forward`, `full`, or `bounded-<duration>` |
| `migrate_from` | Old model name (or `schema.name`) whose data this model takes over; see [Model migrations](migrations.md). Also valid on snapshot, table, and view models |
| `migrate_force` | `true` replaces a destination that already has its own build history during a migration. Incremental and snapshot models only |
| `old_name_view` | How long a [compatibility view](migrations.md#old-names) keeps the old name working after a migration, such as `7d`, or `false` for none. Overrides `[migrations] old_name_views`; valid on every model |

See [Incremental](../incremental.md) for full semantics.

Unknown `on_schema_change` or `replay_on_change` values fail compilation, in `MODEL()` headers, `[defaults]` and `[path_defaults]`. The error names the value and lists the valid ones. `bounded-<duration>` needs a positive duration such as `bounded-14d`.

## Snapshot fields

| Field | Description |
|-------|-------------|
| `unique_key` | Columns identifying one logical record |
| `snapshot_strategy` | `timestamp` or `check` |
| `updated_at` | Source update timestamp for the timestamp strategy |
| `check_columns` | Columns compared by the check strategy, or `[*]` |
| `observed_at` | Observation timestamp for historical inputs |
| `historical_input` | `snapshot` or `changes` |
| `initial_valid_from` | Initial validity policy for first-seen rows |
| `invalidate_hard_deletes` | Close records that disappear from current-state input |
| `valid_from_column` | Override the generated valid-from column name |
| `valid_to_column` | Override the generated valid-to column name |
| `snapshot_full_refresh` | Snapshot full-refresh safety policy |
| `snapshot_schema_change` | Snapshot schema-change policy |

See [Snapshots](../snapshots.md) for strategy combinations, defaults, and safety behavior.

## Custom materialization fields

| Field | Description |
|-------|-------------|
| `config` | Arbitrary values passed to `ctx.config` |
| `placeholders` | Defaults for runtime `@@@placeholder` tokens |

## Diff fields

| Field | Description |
|-------|-------------|
| `row_diff_exclude_columns` | Columns excluded from row-level comparison |
| `row_diff_tolerances` | Numeric comparison tolerances |
| `row_diff_sample_rows` | Deterministic unique-key sample size; `0` disables inherited sampling |
| `row_diff_sample_seed` | Integer seed used for deterministic key hashing |

## Execution time limit

`max_duration` bounds how long one build attempt of a model may run. It has no default: a model
without it, or with `max_duration "disabled"`, runs until it finishes. Set it in the usual layers,
with the `MODEL()` header taking precedence over the nearest path default, and the path default over
`[defaults]`:

```toml
[defaults]
max_duration = "30m"

[path_defaults."marts/order_history"]
max_duration = "2h"
```

```sql
MODEL (
  description 'Daily customer order counts.',
  materialized table,
  max_duration "10m"
);
```

The limit is a positive fixed duration such as `"90s"`, `"15m"` or `"1h30m"`. One deadline covers the
whole attempt, starting when the model begins executing: its hooks, statements, attached audits and
every microbatch. Time spent waiting for upstream models or for a free worker does not count.

At the deadline SQLBuild cancels the model's running statements through the adapter (see the
[adapter table](../../cli/build.md#duration-limit)), runs no further statements
for the attempt, and reports the model as timed out with the elapsed time, the limit, where it was
set, the cancellation outcome and the query IDs it saw. Statements that already completed are not
undone, but the attempt stops before any later promotion or swap, so a staged table is not
published. Models that depend on it are skipped as for any failure, and independent models continue.
A model that finishes successfully just after its limit keeps its successful result.

The per-model limit is separate from the target's whole-build
[`max_duration`](../../cli/build.md#duration-limit). When both apply, each
statement is bounded by whichever deadline comes first.
