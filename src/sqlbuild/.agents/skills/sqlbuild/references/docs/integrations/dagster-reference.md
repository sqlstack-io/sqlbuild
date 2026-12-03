<!-- generated-by: sqlbuild skills -->

# API Reference

> Dagster integration classes, decorators, and translator hooks.

Online: https://sqlbuild.com/docs/integrations/dagster-reference/

## Contents

- SqlBuildProject
- SqlBuildCliResource
- SqlBuildCliInvocation
- sqlbuild_assets and sqlbuild_scenario_checks
- SqlBuildDagsterTranslator

## SqlBuildProject

Manages project paths and DAG artifact generation:

```python
from sqlbuild.integrations.dagster import SqlBuildProject

project = SqlBuildProject(
    project_dir="my_sqlbuild_project",
    target_path="target",
    dag_filename="sqlbuild_dag.json",
    sqb_command=("sqb",),
    prepare_project_cli_args=("compile", "--dag"),
)
```

| Member | Description |
| --- | --- |
| `dag_path` | Full path to `sqlbuild_dag.json` (`project_dir / target_path / dag_filename`) |
| `prepare()` | Runs `sqb compile --dag <dag_path>`; raises `DagsterProjectPrepareError` on failure |
| `prepare_if_dev()` | Calls `prepare()` only when `DAGSTER_IS_DEV_CLI` is set |

## SqlBuildCliResource

Dagster `ConfigurableResource` that runs the `sqb` CLI:

```python
from sqlbuild.integrations.dagster import SqlBuildCliResource, SqlBuildProject

resource = SqlBuildCliResource(SqlBuildProject(project_dir="my_sqlbuild_project"))
# Or pass explicit project_dir="...", sqb_command=["sqb"], dag_path="..."
```

Call `resource.cli(["build"], context=context, raise_on_error=True)` to return a
`SqlBuildCliInvocation`.

## SqlBuildCliInvocation

| Member | Description |
| --- | --- |
| `wait()` | Stream stdout/stderr until exit and return `self` |
| `stream()` | Wait for exit, parse execution JSON, yield `MaterializeResult` and `AssetCheckResult` events, and raise `Failure` on non-zero exit (if `raise_on_error=True`) |
| `is_successful()` | `True` when `returncode == 0` |
| `get_error()` | Returns a Dagster `Failure` if failed, else `None` |
| `get_artifact(name)` | Reads a JSON artifact from `target/` |
| `stdout`, `stderr`, `returncode`, `execution_payload` | Captured output, exit code, and parsed execution JSON |

### Logging and failure metadata

Commands and subset counts log at `INFO` (full selector lists at `DEBUG`). Failed checks log at
`ERROR` and warn checks at `WARNING` with failing row counts.

On failure, `Failure` lists up to 10 failed checks/assets at the top of the description, and
attaches metadata keys: `command`, `project_dir`, `selection_count`, `selector_file`,
`execution_status`, `incomplete_assets`, `failed_checks` (up to 100 entries), `failed_check_count`,
and `microbatch_limits` (or `stdout_tail`/`stderr_tail` when no execution JSON was written).

## sqlbuild_assets and sqlbuild_scenario_checks

```python
from sqlbuild.integrations.dagster import sqlbuild_assets, sqlbuild_scenario_checks

@sqlbuild_assets(
    project=project,                 # or dag=path_or_dict (mutually exclusive)
    translator=MyTranslator(),       # optional
    name="my_sqlbuild_assets",       # optional
    include_scenario_checks=True,    # default: True
    required_resource_keys={"sqb"},  # optional
)
def my_assets(context, sqb):
    yield from sqb.cli(["build"], context=context).stream()

@sqlbuild_scenario_checks(project=project)
def my_scenario_checks(context, sqb):
    yield from sqb.cli(["scenario", "test"], context=context).stream()
```

If neither `project` nor `dag` is passed, SQLBuild looks for `target/sqlbuild_dag.json` in the
current directory.

## SqlBuildDagsterTranslator

Subclass to customize how DAG nodes and checks map to Dagster:

| Method | Default behavior |
| --- | --- |
| `get_asset_key(node)` | Source `meta.dagster.asset_key`, else `AssetKey(node["asset_key"])` (`("asset", name)` / `("loader", name)` for Python nodes) |
| `is_asset_node(node)` / `is_asset_check(check)` | Include all (`True`). Override to filter Dagster ownership without altering SQLBuild's graph |
| `get_group_name(node)` | Authored `group`, project name, then `sqlbuild` |
| `get_tags(node)` | `sqlbuild/kind` plus node tags |
| `get_metadata(node)` | Identity, selector, path, target, SQL, columns, lineage, materialization, and authored metadata |
| `get_description(node)` | Node description |
| `get_check_name(check)` | `"{kind}__{name}"` with optional column/target suffix |
| `get_check_metadata(check)` | Check ID, kind, name, and selector |

Sources can set a custom Dagster key directly in YAML without a custom translator:

```yaml
sources:
  - name: raw__orders
    description: Orders
    meta:
      dagster:
        asset_key: [warehouse, raw, orders]
```

### Node and check payloads

```json
{
  "id": "model:fact_orders",
  "kind": "model",
  "name": "fact_orders",
  "asset_key": ["dev", "fact_orders"],
  "target": { "database": null, "schema": "dev", "name": "fact_orders", "qualified_name": "dev.fact_orders" },
  "path": "sql/models/marts/fact_orders.sql",
  "description": "Order fact table.",
  "tags": ["marts"],
  "columns": [{ "name": "order_id", "type": "INTEGER" }],
  "materialization_type": "table"
}
```

```json
{
  "id": "audit:not_null:model:fact_orders:order_id",
  "kind": "audit",
  "name": "not_null",
  "checked_asset_ids": ["model:fact_orders"],
  "path": "sql/audits/generic/not_null.sql",
  "severity": "error",
  "attached_target_name": "fact_orders",
  "attached_column_name": "order_id"
}
```

Scenario checks also include `assertion_names`, `expected_model_names`, and `fixture_refs`.
