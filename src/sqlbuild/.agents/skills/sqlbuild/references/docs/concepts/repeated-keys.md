<!-- generated-by: sqlbuild skills -->

# Repeated keys

> What a keyed incremental write does when its rows repeat a key, and how newest_by picks one.

Online: https://sqlbuild.com/docs/concepts/repeated-keys/

A merge, or a `delete_insert` keyed by `unique_key`, writes one row per key. A build whose rows hold
a key more than once fails with `R018` before writing them, naming up to five keys and how many rows
hold each. Set `newest_by` to keep each key's newest row instead:

```sql
MODEL (
  description "Latest status per order",
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_id],
  newest_by updated_at,
);

SELECT order_id, status, updated_at FROM __source("order_events")
```

| Setting | Which row of a repeated key is written |
| --- | --- |
| Default (`on_duplicate_keys fail`) | None: the run fails with `R018` and writes nothing |
| `newest_by updated_at` | The row with the highest value; a NULL loses |
| `newest_by [mod_date, mod_time]` | Compared in order: a later column breaks a tie |

`newest_by` also applies against the table: a row overwrites its key's row only when it isn't
older. A tie overwrites, and a NULL never overwrites a value. A cursor `delete_insert` compares only
with rows outside the window it replaces. The build reports how many rows it skipped, counting both
older rows of a repeated key and rows older than the table's, as in
`2 older rows skipped: newest_by updated_at`.

## Ties, NULLs and where the check runs

- Rows that tie on every `newest_by` column fail with `R018`, since none of them is the newest.
- In a keyed `delete_insert`, two rows whose key holds a NULL in the same columns repeat that key.
  A merge refuses any key that holds a NULL with `R014` before it checks for repeats. See
  [Incremental models](incremental.md).
- The check runs on every build: a first build, a `--full-refresh` and each later run. On a
  first build or a `--full-refresh`, `newest_by` keeps each key's newest row.
- `append`, `replace_key` and microbatch models keep every row. A `newest_by` from `[defaults]` or
  `[path_defaults]` doesn't apply to them.
- In the MODEL header of an `append`, `replace_key` or microbatch model, `newest_by` fails with
  `P001`: `newest_by requires incremental_strategy merge, or delete_insert with unique_key, outside
  microbatch`.
- `newest_by` can't name a `unique_key` or `merge_exclude_columns` column. Set `newest_by` or
  `on_duplicate_keys` in the MODEL header, `[defaults]` or `[path_defaults]`. A layer that sets one
  drops the other from the layers below.
