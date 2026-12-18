<!-- generated-by: sqlbuild skills -->

# Constants

> Define reusable compiler-validated values and reference them safely from SQL.

Online: https://sqlbuild.com/docs/concepts/constants/

## Contents

- Create a constant
- Use a constant
- Scalar values
- Dates and timestamps
- Naming rules
- More constant features

Constants give a name to a value used in SQL. SQLBuild validates the value during compilation and
asks the active adapter to render it safely for its SQL dialect. Constant values are data, never raw
SQL snippets.

## Create a constant

Put project-wide constants under the top-level `sql/constants/` directory. Files are discovered
recursively, and one file may contain more than one declaration.

```text
my_project/
├── sql/
│   ├── constants/
│   │   ├── commerce/
│   │   │   └── thresholds.sql
│   │   └── reporting_day.sql
│   └── models/
└── sqlbuild_project.toml
```

```sql
-- sql/constants/commerce/thresholds.sql
CONSTANT (name min_items, value 7);
CONSTANT (name fallback_source, value "web");
CONSTANT (name enabled, value true);
CONSTANT (name ratio, value 0.75);
CONSTANT (name missing_value, value null);
```

Folders below `sql/constants/` are organizational. They do not change where project-wide constants are
available.

## Use a constant

Reference a constant with `@const("name")`:

```sql
SELECT *
FROM order_batches
WHERE item_count >= @const("min_items")
  AND source = @const("fallback_source")
```

References work in model queries, SQL hooks, SQL functions, audits, unit tests, scenarios, and
inline source expressions. An unknown constant fails compilation.

## Scalar values

Constants support strings, signed integers, booleans, finite floating-point numbers, exact
decimals, dates, timestamps, and `null`. Integers use a portable signed 64-bit range. `NaN` and
positive or negative infinity are rejected.

Use `type decimal` with a quoted value when decimal precision must be exact:

```sql
CONSTANT (
  name usd_rate,
  type decimal,
  value "2.4700",
);
```

SQLBuild parses the quoted value directly as a decimal rather than first converting it to a binary
float. An incompatible `type` and `value` fails compilation.

## Dates and timestamps

Give a fixed date one name with `type date`, so every comparison uses the same date and a reader
sees what it means:

```sql
-- sql/constants/history_start_date.sql
CONSTANT (name history_start_date, type date, value "2025-01-01");
```

```sql
WHERE ordered_on >= @const("history_start_date")
```

The value is quoted ISO text. A constant without a `type` stays a string, even when its text looks
like a date.

| Type | Accepted value | Example |
|------|----------------|---------|
| `date` | `YYYY-MM-DD` | `"2025-01-01"` |
| `timestamp` | A date and a time, with no UTC offset | `"2025-01-01 09:30:00"` |
| `timestamptz` | A date, a time and `Z` or a UTC offset | `"2025-01-01 09:30:00+02:00"` |

The time may use `T` or a space after the date, may leave out seconds, and may have up to six
fractional digits. An offset may follow a space and may be written `+02`, `+0200` or `+02:00`. A
value that is not a real calendar date, such as `"2025-02-30"`, fails compilation, and so does a
`timestamp` with an offset or a `timestamptz` without one.

Each adapter renders the constant as a typed value:

| Adapter | `date` | `timestamp` | `timestamptz` |
|---------|--------|-------------|---------------|
| DuckDB, MotherDuck, PostgreSQL | `DATE '…'` | `TIMESTAMP '…'` | `TIMESTAMP WITH TIME ZONE '…'` |
| Snowflake | `DATE '…'` | `CAST('…' AS TIMESTAMP_NTZ)` | `CAST('…' AS TIMESTAMP_TZ)` |
| BigQuery | `DATE '…'` | `DATETIME '…'` | `TIMESTAMP '…'` |
| Databricks | `DATE '…'` | `TIMESTAMP_NTZ '…'` | `TIMESTAMP '…'` |
| SQL Server | `CAST(N'…' AS DATE)` | `CAST(N'…' AS DATETIME2(6))` | `CAST(N'…' AS DATETIMEOFFSET(6))` |
| ClickHouse | `toDate32('…')` | `parseDateTime64BestEffort('…', 6, 'UTC')` | `parseDateTime64BestEffort('…', 6, 'UTC')` |
| SQLite | `'…'` | `'…'` | `'…'` |

Python macros receive a `date` constant as a `datetime.date` and a timestamp as a
`datetime.datetime`. The [`SQBRDECLARATION104`](rules/named-decision-rules.md) Rule finds
fixed dates written into comparisons.

## Naming rules

Public constant names must be unique among public constants and cannot begin with `_`. Enum,
constant, and macro names use separate namespaces, so an enum and a constant may share a name.

## More constant features

    Lists, sets, objects, and native array rendering.
    Keep a constant private to one model.

To limit a constant to one folder, or to that folder and its child folders, see
[Declarations and Scopes](declaration-scopes.md).
