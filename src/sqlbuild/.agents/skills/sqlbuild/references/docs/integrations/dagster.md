<!-- generated-by: sqlbuild skills -->

# Overview

> Orchestrate SQLBuild pipelines with Dagster scheduling, retries, and asset UI.

Online: https://sqlbuild.com/docs/integrations/dagster/

## Contents

- Install
- Try it
- How it works
- Quickstart
- Asset selection
- Checks
- Execution correlation
- Scenarios as checks
- Project preparation
- Translator

SQLBuild includes a Dagster integration that maps your project's models, sources, seeds, functions, loaders, assets, tests, audits, scenarios, and Python checks into Dagster assets and asset checks. SQLBuild handles the SQL transformation layer. Dagster handles scheduling, retries, alerting, and the asset-centric UI.

## Install

```bash
uv pip install 'sqlbuild[dagster]'
# or
pip install 'sqlbuild[dagster]'
```

This installs `dagster` and `dagster-webserver` alongside SQLBuild.

## Try it

```bash
sqb playground --template dagster
cd sqlbuild-playground
dagster dev -f definitions.py
```

This creates a Dagster code location with a `definitions.py` that includes asset definitions, scenario checks, and a configured resource, next to the waffle shop SQLBuild project in `waffle_shop/`. Dagster code stays outside the SQLBuild project directory. Open the Dagster UI, materialize the assets, then run the scenario checks.

## How it works

1. `sqb compile --dag` generates a static `sqlbuild_dag.json` artifact with your project's full graph (nodes, edges, checks)
2. `@sqlbuild_assets()` reads the artifact and creates one Dagster `AssetSpec` per source, seed, model, function, loader, and asset, with dependency edges preserved. A [load](../concepts/sources.md#loads) isn't an asset: each source it fills depends on what the load runs after
3. `SqlBuildCliResource` shells out to `sqb build`, `sqb test`, `sqb scenario test`, etc. as subprocesses
4. Execution results (materializations, audit pass/fail, scenario outcomes) are read from SQLBuild's structured integration-result stream and emitted as Dagster `MaterializeResult` and `AssetCheckResult` events

SQLBuild tests, audits, and Python checks become Dagster asset checks. Scenarios become asset checks attached to the models they exercise.

## Quickstart

```python
# definitions.py
from sqlbuild.integrations.dagster import (
    SqlBuildCliResource,
    SqlBuildProject,
    sqlbuild_assets,
)
import dagster as dg

project = SqlBuildProject(project_dir="my_sqlbuild_project")
project.prepare_if_dev()  # auto-generates DAG artifact in dagster dev

@sqlbuild_assets(project=project)
def my_sqlbuild_assets(context: dg.AssetExecutionContext, sqb: SqlBuildCliResource):
    yield from sqb.cli(["build"], context=context).stream()

defs = dg.Definitions(
    assets=[my_sqlbuild_assets],
    resources={"sqb": SqlBuildCliResource(project)},
)
```

```bash
dagster dev -f definitions.py
```

`definitions.py` belongs to your Dagster code location and sits next to the SQLBuild project directory (`my_sqlbuild_project/` here), not inside it. SQLBuild projects contain no orchestrator code.

Dagster discovers every SQLBuild model, loader, and asset as a Dagster asset. Selecting a subset in the Dagster UI automatically scopes the `sqb build` invocation to those nodes via `--select`.

For production deployments, use `project.prepare()` or `sqb compile --dag` to generate the DAG artifact explicitly in your CI pipeline.

## Asset selection

When you select a subset of assets in the Dagster UI, the integration automatically:

1. Maps selected Dagster asset keys back to SQLBuild node names using the DAG artifact
2. Writes the selectors to a temporary file
3. Passes `--select-file` to the `sqb` CLI so only the selected models are built

This means Dagster's asset subsetting works naturally with SQLBuild's selector system.

An explicit `--select`, `--select-file`, or `--exclude` supplied by application code takes
precedence; SQLBuild does not silently combine it with Dagster's implicit asset selection.

## Checks

SQLBuild tests, audits, scenarios, and Python checks are registered as Dagster asset checks:

- **Unit tests** become checks attached to the models they test
- **Audits** become checks attached to the model, source, or seed they audit, with severity mapped to `AssetCheckSeverity.ERROR` or `AssetCheckSeverity.WARN`. A singular audit that runs at the end of the build becomes a check on each model it reads
- **Scenarios** become checks attached to the models they exercise
- **Python checks** (`@check`) become checks attached to the assets or loaders they validate

Check results are emitted with pass/fail status and metadata from the execution JSON.

## Execution correlation

When a Dagster execution context is passed to `sqb.cli`, SQLBuild propagates bounded orchestration
metadata to command-output and lifecycle records:

- integration name (`dagster`)
- Dagster run ID and job name
- step/op key
- retry number
- partition key, when the run is partitioned

Lifecycle events remain SQLBuild's immutable execution facts. Human stdout/stderr remains a
correlated troubleshooting transcript; the integration does not parse terminal text to establish
resource status. See [Observability](../concepts/observability.md).

## Scenarios as checks

Scenarios can be included as asset checks alongside tests and audits (the default), or run separately:

```python
from sqlbuild.integrations.dagster import sqlbuild_assets, sqlbuild_scenario_checks

# Include scenario checks with other assets (default)
@sqlbuild_assets(project=project, include_scenario_checks=True)
def my_assets(context, sqb):
    yield from sqb.cli(["build"], context=context).stream()

# Or run scenarios separately
@sqlbuild_scenario_checks(project=project)
def my_scenario_checks(context, sqb):
    yield from sqb.cli(["scenario", "test"], context=context).stream()
```

## Project preparation

`SqlBuildProject.prepare()` regenerates the DAG artifact by running `sqb compile --dag`. Use `prepare_if_dev()` to only regenerate during local development:

```python
project = SqlBuildProject(project_dir="my_sqlbuild_project")
project.prepare_if_dev()  # only runs when DAGSTER_IS_DEV_CLI is set
```

This keeps the Dagster UI in sync with your latest model changes during development without regenerating in production.

## Translator

Customise how SQLBuild nodes map to Dagster assets by subclassing `SqlBuildDagsterTranslator`:

```python
from sqlbuild.integrations.dagster import SqlBuildDagsterTranslator
import dagster as dg

class MyTranslator(SqlBuildDagsterTranslator):
    def get_asset_key(self, node):
        # Prefix all asset keys with the project name
        return dg.AssetKey(["my_project", *node["asset_key"]])

    def get_group_name(self, node):
        # Group by materialization type instead of kind
        return node.get("materialization_type", "other")

@sqlbuild_assets(project=project, translator=MyTranslator())
def my_assets(context, sqb):
    yield from sqb.cli(["build"], context=context).stream()
```

See the [API reference](dagster-reference.md) for all translator methods.
