<!-- generated-by: sqlbuild skills -->

# Factories

> Generate Python nodes programmatically with @factory.

Online: https://sqlbuild.com/docs/concepts/python-nodes/factories/

A `@factory` function generates [assets](assets.md),
[loaders](loaders.md), or [checks](checks.md)
programmatically when you have many similar definitions.

## Defining a factory

A `@factory` function takes **no arguments** and returns one or more decorated node functions (a
single node, list, tuple, or set):

```python
# python/nodes/exports/assets.py
from sqlbuild.factories import factory
from sqlbuild.assets import asset

TABLES = ["orders", "customers", "payments"]

@factory
def export_assets():
    nodes = []
    for table in TABLES:
        @asset(name=f"export_{table}", tags=("export",))
        def export(ctx, table=table):
            """Export one table to object storage."""
            return ctx.result(metadata={"table": table}, materialized=True)
        nodes.append(export)
    return nodes
```

Generated nodes participate in selection, planning, the DAG, and integrations identically to
hand-written nodes. Always pass an explicit unique `name=` to each generated node.

## Placement and mixed-kind factories

Place factories in `python/nodes/` using the filename that matches what they emit (`loaders.py`,
`assets.py`, `checks.py`, or `factory.py` for mixed kinds; see
[The `python/nodes/` folder](overview.md#the-pythonnodes-folder)). One
factory can return a complete pipeline:

```python
# python/nodes/orders/factory.py
from sqlbuild.factories import factory
from sqlbuild.loaders import loader
from sqlbuild.assets import asset
from sqlbuild.checks import check

@factory
def orders_pipeline():
    @loader(name="raw_orders")
    def load(ctx):
        """Load orders from the storefront API."""
        return fetch_orders()

    @asset(name="orders_export", depends_on=load)
    def export(ctx):
        """Export the order summary."""
        return ctx.result(materialized=True)

    @check(depends_on=export)
    def orders_export_check(ctx):
        """Check that the orders export is ready."""
        return ctx.pass_(message="export ready")

    return [load, export, orders_export_check]
```

Generated nodes follow the same rules as hand-written nodes, including the
[SQL boundary](overview.md#the-sql-boundary) and managed-source binding.
