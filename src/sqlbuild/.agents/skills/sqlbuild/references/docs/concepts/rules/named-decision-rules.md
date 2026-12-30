<!-- generated-by: sqlbuild skills -->

# Named-decision Rules

> Require enums and constants instead of bare strings, numbers and dates in comparisons.

Online: https://sqlbuild.com/docs/concepts/rules/named-decision-rules/

The named-decision Rules find business decisions written as bare values, such as
`region = 'north'` or `ordered_on >= '2025-01-01'`. A named enum member or constant says what the
value means and changes in one place. Select the family or the codes you want:

```toml
[rules]
select = ["SQBRDECLARATION"]
```

| Code | Name | Reports |
|---|---|---|
| `SQBRDECLARATION101` | `named-enum-decisions` | A column of an enum type compared with a bare string, or normalized before the comparison |
| `SQBRDECLARATION102` | `named-numeric-decisions` | A number other than `-1`, `0` or `1` compared with a column |
| `SQBRDECLARATION103` | `named-string-decisions` | A quoted string compared with a column |
| `SQBRDECLARATION104` | `named-date-decisions` | A fixed date or timestamp compared with a column |

Each Rule checks `=`, `<>`, `<`, `<=`, `>`, `>=`, `BETWEEN` and `IN (...)` lists in `WHERE`,
`JOIN ... ON` and `CASE WHEN` conditions. It checks every CTE, every `UNION`, `INTERSECT` and
`EXCEPT` branch, and every subquery in `FROM` or a join.

## Strings and dates need a name

```sql
WHERE o.ordered_on >= '2025-01-01'
  AND o.region = 'north'
```

```text
error[SQBRDECLARATION104]: fixed date comparison: o.ordered_on >= '2025-01-01'
  --> sql/models/orders.sql:7:7
  = help: Declare the date as a CONSTANT with type date and compare through @const("<name>"), for example CONSTANT (name history_start_date, type date, value "2025-01-01"); compare a computed date, such as CURRENT_DATE - INTERVAL '7 days', when the date should move.

error[SQBRDECLARATION103]: unnamed string comparison: o.region = 'north'
  --> sql/models/orders.sql:8:7
  = help: Compare through @enum("<enum>").<MEMBER> when the column has a fixed set of values, or declare the value as a CONSTANT and compare through @const("<name>"), for example status = @enum("order_status").OPEN.
```

Declare the date as a [typed date constant](../constants.md#dates-and-timestamps), and the
region as a constant or an enum member:

```sql
WHERE o.ordered_on >= @const("history_start_date")
  AND o.region = @const("home_region")
```

When the date should move, compare a computed date instead, such as
`o.ordered_on >= CURRENT_DATE - INTERVAL '7 days'`.

## What counts as a fixed date

`SQBRDECLARATION104` reports these values:

- a quoted date or timestamp, such as `'2025-01-01'`, `'2025-01-01T09:30:00Z'` or
  `'2025-01-01 09:30:00 +02:00'`;
- a typed literal, such as `DATE '2025-01-01'` or `TIMESTAMP '2025-01-01 09:30:00'`;
- a quoted value cast to a date or timestamp type, such as `'2025-01-01'::DATE` or
  `CAST('2025-01-01' AS TIMESTAMP_TZ)`.

Its fix names the constant type to use: `date` for a day, `timestamp` for a time without an offset,
and `timestamptz` for a time with `Z` or an offset.

## Details

- `SQBRDECLARATION103` checks models and SQL macro bodies, but skips SQL tests. A macro such as
  `@stage = 'PLACED'` gets one finding at its definition. Use `@stage = @enum("order_status").PLACED`.
- A value written through `@const(...)` or `@enum(...)` passes, even when the same text appears
  elsewhere in the query. Constants and SQL macro bodies can use project variables such as
  `@@phase`. They cannot use `@@ENV:NAME` or `@@CTX:name`.
- `SQBRDECLARATION103` skips the empty string `''` and dates, which `SQBRDECLARATION104` reports.
- `SQBRDECLARATION103` skips a column of an enum type when `SQBRDECLARATION101` is selected, so the
  comparison gets one finding.
- Values passed to functions, such as `DATE_TRUNC('month', ordered_on)` or
  `DATEADD('day', -7, CURRENT_DATE())`, are not compared with a column and pass.
- `LIKE` patterns, projected booleans such as `region = 'north' AS is_north`, and `IN` subqueries
  are not checked.
