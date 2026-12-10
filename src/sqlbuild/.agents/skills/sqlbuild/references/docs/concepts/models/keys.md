<!-- generated-by: sqlbuild skills -->

# Declared keys

> Declare a model's primary and foreign keys and let SQLBuild audit them on every build.

Online: https://sqlbuild.com/docs/concepts/models/keys/

## Contents

- Single-column keys
- Composite keys
- Audits you already declared
- Keys in the warehouse
- Errors
- Details

Declare a model's primary key and foreign keys in its `MODEL()` header. SQLBuild makes the key
columns non-nullable and adds the audits that prove the keys hold, at `error` severity, so a
build with a duplicate key or an orphaned reference fails before promotion.

```sql
MODEL (
  materialized table,
  columns (
    order_id (type INTEGER, key primary),
    customer_id (type INTEGER, references (to __ref("customers"), field "customer_id")),
  ),
);
```

## Single-column keys

Mark one column `key primary`. The column becomes `nullable false` and gets the `not_null` and
`unique` audits.

Add `references (to <target>, field "<column>")` to a column that points at another model, source
or seed. The target is `__ref("...")`, `__source("...")` or `__seed("...")`. The column gets the
`relationships` audit with the same `to` and `field`.

## Composite keys

Declare keys that span several columns in a `keys` block next to `columns`:

```sql
MODEL (
  materialized table,
  columns (
    region (type VARCHAR),
    order_id (type INTEGER),
    customer_region (type VARCHAR),
    customer_id (type INTEGER),
  ),
  keys (
    primary [region, order_id],
    foreign [
      (columns [customer_region, customer_id], to __ref("customers"), fields [region, customer_id]),
    ],
  ),
);
```

| Entry | Adds |
| --- | --- |
| `primary [a, b]` | `not_null` on each column and `unique (columns [a, b])` |
| `primary [a]` | `not_null` and `unique` on the column |
| `foreign [(columns [...], to ..., fields [...])]` | `relationships` with the same `columns`, `to` and `fields` |

A one-column key may use either form. A foreign key in the `keys` block lists its local `columns`
and the target's `fields` in matching order.

## Audits you already declared

When a column or model already declares the audit a key needs, SQLBuild keeps that audit and runs
it at `error` severity instead of adding a second copy. Its name, description and run scope stay
as you wrote them.

```sql
order_id (key primary, audits [unique (severity warn)])
```

This runs one `unique` audit on `order_id`, at `error` severity.

## Keys in the warehouse

On BigQuery, SQLBuild also writes the keys onto the built table, where the query optimizer and BI
tools read them. The warehouse doesn't check these keys; the audits do.

| Warehouse | Written on the table |
| --- | --- |
| BigQuery | `PRIMARY KEY (...) NOT ENFORCED` and `FOREIGN KEY (...) REFERENCES ... NOT ENFORCED` |
| Other warehouses | Nothing; the audits check the keys |

A foreign key reaches the warehouse only when it references another table or incremental model
whose declared primary key is exactly its `fields`, in the same order. Other foreign keys, including
those to views, sources, seeds and the model itself, are checked by their audit only, and the plan
shows one `AUDIT_ONLY_FOREIGN_KEYS` note for the model.

When you change or remove a declared key, the model's next build alters the table to match. An
incremental model keeps its rows.

## Errors

| Declaration | Error |
| --- | --- |
| `key primary` on more than one column | Use `keys (primary [...])` for a composite key |
| A primary key both on a column and in `keys` | Declare it in one place |
| `key primary` with `nullable true` | `P002`: a key column is never null |
| A key names a column the header doesn't declare | Declare the column in `columns` |
| `columns` and `fields` of different lengths | List one target field per column |
| An audit that backs a key sets `thresholds` | Remove the thresholds |
| `key primary` on a column inherited from `model_schema` | Declare the key column in the model's own `columns` |

## Details

- Declared keys live in the model's own header. A `SCHEMA()` doesn't accept `key`, `references` or
  `keys`.
- A primary key column must be one of the model's own columns, not one inherited from its
  `model_schema`. An inherited column can still declare `references`.
- `unique` and `relationships` skip rows where any key column is `NULL`. The `not_null` audits on
  primary key columns catch those rows.
- On BigQuery, rebuilding a table removes the foreign keys other tables declare to it. They return
  when those models next build.
- BigQuery can't rename a table that has a primary key, or a column that a key uses. SQLBuild drops
  those keys before such a rename, and the model's next build adds them again.
- BigQuery has no setting that tells its optimizer how far to trust a key. For an `append`
  incremental model, whose audits can't see duplicates against rows already in the table, the
  optimizer still trusts the declared primary key.
- When the warehouse refuses a key, for example a foreign key whose column types differ from its
  target's, the build succeeds and warns, naming the key.
- Both audits also work on their own, at column or model level. See
  [Built-in generic audits](../audits.md#built-in-generic-audits).
