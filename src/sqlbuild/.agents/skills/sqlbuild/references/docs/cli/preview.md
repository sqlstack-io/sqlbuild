<!-- generated-by: sqlbuild skills -->

# sqb preview

> Run one model's query read-only and show its first rows.

Online: https://sqlbuild.com/docs/cli/preview/

`sqb preview` runs one model's compiled query on the active target and shows its first rows. Nothing is written: the row limit sits inside the query, so the warehouse reads no more rows than you asked for.

```bash
sqb preview order_summary --limit 10
```

```
┌──────────┬────────────┐
│ order_id │    name    │
│  BIGINT  │  VARCHAR   │
├──────────┼────────────┤
│        1 │ customer 1 │
│        2 │ customer 2 │
└──────────┴────────────┘
```

## Flags

| Flag | Description |
|------|-------------|
| `model` | The model whose query to preview (positional argument) |
| `--target` | Target to preview on (default: the project's default target) |
| `--limit` | Rows to read, placed in the query (default: 100) |
| `--defer-to <target>` | Read upstream models this target hasn't built from another target; overrides the target's `defer_preview_to` |
| `--json` | Print the result as one JSON object |

## Reading unbuilt upstreams

By default a preview reads only the target it runs on. When an upstream model doesn't exist there, the preview shows no rows and names it:

```
error[C330]: order_summary reads 2 model(s) that don't exist in target 'dev': customers, orders
```

Build those models first, or read them from another target. Set `defer_preview_to` on the target to do that every time:

```toml
[targets.dev]
connection = "local"
schema = "dev"
defer_preview_to = "prod"
```

With the setting, upstream models built on `dev` are still read from `dev`. Only the unbuilt ones are read from `prod`, and the preview prints `Unbuilt upstreams read from prod: orders` on stderr. `--defer-to` overrides the setting for one preview. Builds and plans don't use the setting.

## JSON output

`--json` prints one object on stdout and sends progress to stderr.

| Field | Meaning |
|-------|---------|
| `model`, `target`, `limit` | What was previewed |
| `columns` | Each column's `name` and warehouse `type` |
| `rows` | The rows, as arrays in column order |
| `read_from` | `{"target", "models"}` when unbuilt upstreams were read from another target, else `null` |
| `sql` | The query the warehouse ran, with its limit |
| `seconds` | How long connecting and running the query took |
| `unbuilt` | The upstream models no readable target has built; present instead of `rows` |
| `error` | `{"code", "message", "help"}` when the preview failed; present instead of `rows` |

## Previewing through a server

In a shared `sqb server`, the UI asks the target's location to run the preview, and the location returns the same JSON object without its `sql` field. The request needs the `data.preview` permission on that location and target, which the developer and admin roles have ([Server access](../concepts/orchestration/server-access.md)).

- A request that names a target to read unbuilt upstreams from also needs `data.preview` on that target.
- Only the person who asked can read a preview's rows.
- The server accepts limits from 1 to 1,000, and at most 20 previews wait per target.

## Exit codes and errors

| Code | Exit | Meaning | Fix |
|------|------|---------|-----|
| `C330` | 1 | An upstream model doesn't exist on the target or the deferred target | Build it, or set `--defer-to` or `defer_preview_to` |
| `C331` | 1 | The name isn't a SQL model, so it has no query | Preview a SQL model |
| `C332` | 1 | `--limit` is below 1 | Pass a limit of 1 or more |

## Limitations

- On SQL Server, a model whose query starts with `WITH` or ends with `ORDER BY` can't be previewed, because SQL Server doesn't allow either inside the subquery that holds the row limit.
