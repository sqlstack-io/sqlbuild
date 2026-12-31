<!-- generated-by: sqlbuild skills -->

# Python nodes

> Loaders, assets, and checks as first-class nodes in the SQLBuild graph.

Online: https://sqlbuild.com/docs/concepts/python-nodes/overview/

## Contents

- The `python/nodes/` folder
- The SQL boundary
- Decorators and identity
- Running a node on some targets only
- Runtime context
- Returns, skips, and result persistence
- Selection and lifecycle

Python nodes are decorated Python functions under `python/nodes/` that run as first-class nodes in
the SQLBuild DAG alongside SQL models.

| Kind | Decorator | Purpose |
| --- | --- | --- |
| [Loader](loaders.md) | `@loader` | Load external data into a managed source |
| [Asset](assets.md) | `@asset` | Run Python computation, side effects, or external exports |
| [Check](checks.md) | `@check` | Validate assets, loaders, or SQL relations |

You can also generate nodes programmatically with [`@factory`](factories.md)
or dynamically per item with [`@discover`](discovered-nodes.md).

## The `python/nodes/` folder

SQLBuild imports `.py` files under `python/nodes/` recursively (skipping `__init__.py`) and
registers decorated functions. Place each node in its own folder with a filename matching what it
declares (other declaration filenames fail with `D011`):

| File | Declares |
| --- | --- |
| `loader.py` / `asset.py` | One `@loader` or one `@asset` |
| `checks.py` | `@check` functions, or a check-only `@factory` |
| `loaders.py` / `assets.py` | A loader-only or asset-only `@factory` |
| `factory.py` | A mixed-kind `@factory` |

A node folder can contain one declaration file plus `checks.py` and helper modules (`main.py`,
`constants.py`, `models.py`). `@discover` and `@audit_factory` may sit in any module under
`python/nodes/`. Grouping by domain (such as `python/nodes/orders/`) is recommended and required
when [Python Rules](../rules/python-rules.md#laying-out-pythonnodes) are enabled. Python
files outside supported project folders fail compilation with `D016`; see
[Project layout](../project-configuration.md#project-layout).

## The SQL boundary

**SQL models never depend on Python nodes.** Dependencies flow one way:

- SQL models depend only on SQL resources (models, sources, seeds, functions).
- Python data enters SQL only through a **loader filling a managed source**:
  `loader -> source -> model`.
- Assets and checks can **read** SQL models, sources, and seeds via typed references
  ([SQL references](sql-references.md)), which schedules them after those
  SQL resources without creating a reverse SQL dependency.

```
            depends_on
  asset ---------------> asset
   |                       |
   | (read only)           v
   |                     asset
   v                       |
 source <-- loader         | check (validates assets/loaders/SQL)
   |
   v
 model (SQL) ----> model (SQL)
```

### Warehouse round trips

When a loader, or a [`load:`](../sources.md#loads) through its `depends_on`,
depends on an asset that reads SQL, data leaves the warehouse and returns through a source
(`model -> asset -> loader -> source -> model`). Round trips are disabled by default; enable them
in `sqlbuild_project.toml`:

```toml
[settings]
allow_warehouse_round_trips = true
```

When enabled:
- `sqb build` runs the read SQL, then the asset, then the loader or load, then downstream models
  (in one run, and ordered across job-group members). A failed asset skips the load and what reads
  it, leaving its source as it was.
- Column lineage restarts at the source.
- `--changed` propagates changes through the chain; if upstream SQL did not rebuild, the loader
  soft-skips so the source keeps its existing data.
- Cycles (an asset reading a model downstream of its own loader or load) fail compilation.

## Decorators and identity

All Python node decorators accept `name` (default: function name), `depends_on` (node functions,
`model()`/`source()`/`seed()` refs, or [`job()`/`tag()`](sql-references.md#depending-on-a-job-or-a-tag)),
`tags`, `group`, `description` (required; defaults to docstring), and `meta`.

Every Python node is fingerprinted by its decorator config and the whole source of every project
module it reaches through calls and imports, including module-level constants, so `sqb plan`
surfaces code diffs and names the modules that changed
([Planning](../planning.md#python-nodes)). Because external inputs are unobserved, runtime skipping
is controlled by the node via `ctx.skip()` ([Planning](../planning.md#python-nodes)).

## Running a node on some targets only

Pass `targets` to `@asset`, `@check`, `@loader` or `@discover` to name the only targets a node
exists on. On any other target its code never runs, and the plan says so.

```python
@asset(targets=["prod"], depends_on=model("orders"))
def push_to_crm(ctx: AssetContext) -> None:
    """Push orders to the CRM."""
```

```text
$ sqb plan --target dev
  push_to_crm   asset · not on this target (only prod)
```

- Each name must be a target the project defines. An unknown name fails compile with D011, naming
  the node and the name, on every target.
- On another target the node is skipped, and its dependents skip as they do after a `"hard"`
  [skip](#returns-skips-and-result-persistence).
- A `for_each` asset applies its `targets` to every item. Without its own `targets`, it takes its
  `@discover` function's, and naming a target the function is not on fails compile.
- Use `ctx.skip()` for what only the code can decide at run time, such as finding no new files.
- SQL models have no `targets`. Jobs have their own; see [Jobs](../orchestration/jobs.md).

## Runtime context

Nodes receive `AssetContext`, `CheckContext`, or `LoaderContext` as `ctx`:

| Helper | Description |
| --- | --- |
| `ctx.run_id`, `ctx.target`, `ctx.target_config`, `ctx.vars`, `ctx.is_reload` | Run metadata, [Target settings](#target-settings), vars, and `--reload` flag |
| `ctx.adapter`, `ctx.connection`, `ctx.query(sql)`, `ctx.execute_sql(sql)`, `ctx.qualify_name(name)` | Warehouse connection and SQL helpers |
| `ctx.log.info(msg)`, `.warning(msg)`, `.error(msg)` | Structured milestone logs ([Logging](#logging)) |
| `with ctx.on_cancel(fn):`, `ctx.cancelled` | Stop external work when the run is cancelled ([Stopping on cancel](#stopping-on-cancel)) |
| `ctx.relation(ref)` | Resolve a declared `model()`/`source()`/`seed()` reference |
| `ctx.result_of(fn)`, `ctx.results_of(fn, limit=N)` | Latest or last N successful results of an upstream node |
| `ctx.providers` | Discovered [providers](providers.md) (also injectable as parameters) |

Assets add `ctx.result(...)`, `ctx.skip(...)`, `ctx.root_run_id`, and `ctx.discovered`
([Discovered nodes](discovered-nodes.md#in-a-node)). Checks add
`ctx.pass_(...)`, `ctx.fail(...)`, and `ctx.warn(...)`.

### Target settings

Read resolved target locations from `ctx.target_config` (read-only; excludes credentials):

| Field | Value |
| --- | --- |
| `name` | Active target name, or `None` |
| `database`, `schema` | Model build database/schema, or `None` when `preserve` / unset |
| `loader_schema` | Default managed-source load schema (`loader_schema`, else `schema`) |
| `database_preserved`, `schema_preserved` | `True` when set to `preserve` |

```python
@asset
def partner_export(ctx):
    """Export orders to the partner staging table."""
    target = ctx.target_config
    staging = f"{target.database}.{target.loader_schema}.partner_staging"
    ctx.execute_sql(f"CREATE OR REPLACE TABLE {staging} AS SELECT * FROM orders")
    return ctx.result()
```

### Logging

Use `ctx.log` for milestone lines (up to 200 per node; streamed live to the run Log tab). Send
high-volume streams (such as subprocess output) to `print()`, which is captured in full in the
Output tab—read subprocess pipes and print them rather than inheriting stdout directly.

### Stopping on cancel

When a run is cancelled, times out, or its run process loses the server, SQLBuild cancels the node's
warehouse statements but can't stop work the node started elsewhere, such as a subprocess or a
remote job. Register a callback for that work with `ctx.on_cancel`:

```python
@asset(cancel_grace="2m")
def partner_sync(ctx):
    """Run the partner sync job."""
    process = subprocess.Popen(["partner-sync", "--full"])
    with ctx.on_cancel(process.terminate):
        process.wait()
    return ctx.result()
```

A cancel calls each callback registered by a `with` block the node is still inside, from another
thread, newest first, within about a second. A callback registered after the cancel runs as soon as
its block starts. Loops that poll can check `ctx.cancelled` instead. A cancelled node is never
retried.

The node's callbacks may run for its cancel grace: `cancel_grace` on `@asset`, else
`cancel_grace` in the target's `execution_limits` or `[settings]`, else 5 seconds. The node ends
`cancelled`. If a callback raised or was still running when the grace ran out, it ends with `R016`
and says that external work may still be running, so check that work yourself.

On a server, the run process waits for its nodes' grace before stopping, up to
[`[server] max_cancel_grace`](../orchestration/server.md#run-process-outages-and-server-restarts),
and the run page shows the nodes stopping.
A run process that loses the server cuts the grace short so it ends before the server gives up on the
run process, but never below 5 seconds. If the server loses the run process while callbacks run, those nodes
fail with `R016`.

## Returns, skips, and result persistence

Assets return `ctx.result(payload=..., metadata=..., materialized=...)` (plain values or `None`
normalize to a successful result) or `ctx.skip(reason, mode="soft" | "hard")`.

| Upstream outcomes | Dependent |
| --- | --- |
| At least one succeeded, the rest soft-skipped | Runs |
| All soft-skipped | Soft-skips: `upstream fetch_orders was not run` |
| Any failed | Skips, naming the failure: `upstream fetch_orders failed` |
| Any `"hard"`-skipped | Skips: `upstream fetch_orders was not run` |

A skipped node skips everything downstream of it, and each of those names the same upstream.

### Result persistence

Node results persist in `_sqlbuild_node_results` across runs so `ctx.result_of` works even when an
upstream is not re-selected:

| Node | Target `schema` | Results table schema |
| --- | --- | --- |
| Loader | Any | The target's `loader_schema` (else `schema`; required for `preserve`, missing fails with `S105`), written through `loader_connection` when set |
| Asset or check | Explicit schema (e.g. `analytics`) | That schema in the target's database |
| Asset or check | `preserve` or `${CTX:...}` | The target's `default_schema` (required for `preserve`; missing fails with `S105`), else the adapter default schema (`main`, `public`, etc.) |

## Selection and lifecycle

Select Python nodes by bare name, typed selector (`asset:orders_export`, `check:...`), tag, or
graph operator (`+orders_export`). Resource names are globally unique across the project.

- **Ingress (pre-SQL):** Loaders and assets feeding sources run before SQL models.
- **Read-side (post-SQL):** Assets reading SQL run after their SQL dependencies (followed by
  round-trip loaders if enabled). Unselected upstreams are read from their existing relation or
  latest persisted result.

| Command | SQL | Loaders / assets | Checks | Audits |
| --- | --- | --- | --- | --- |
| `sqb build` | Yes | Yes | Yes | Yes |
| `sqb build --no-tests --no-audits` | Yes | Yes | No | No |
| `sqb check` | No | No | Selected checks | No |

Pass `--no-python` to skip read-side assets or `--no-load` to skip source loading. Try the
`python_nodes` playground (`sqb playground --template python_nodes`) for a working example.
