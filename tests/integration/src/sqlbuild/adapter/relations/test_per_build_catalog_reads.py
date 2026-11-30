"""Catalog queries Postgres, SQL Server and Databricks send to rebuild existing tables.

Every adapter reads each staging table's columns once, because the node has just created it. Its
other lookups must come from one schema listing per build, whatever the number of models.
"""

from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from tests.integration.src.sqlbuild.adapter.relations._test_types import (
    MissingRelationColumnsTestCase,
    PerBuildCatalogReadTestCase,
)
from tests.integration.src.sqlbuild.adapter.relations.helpers import (
    ADAPTERS,
    DATABASE,
    SCHEMA,
    ScriptedCatalog,
    chain_catalog,
    rebuild_tables,
)


@pytest.mark.parametrize(
    "test_case",
    [
        PerBuildCatalogReadTestCase(
            description="postgres",
            adapter_name="postgres",
            sizes=(5, 50),
            expected_reads=(
                {"existence": 1, "listing": 1, "relation columns": 5},
                {"existence": 1, "listing": 1, "relation columns": 50},
            ),
        ),
        PerBuildCatalogReadTestCase(
            description="sql server",
            adapter_name="sqlserver",
            sizes=(5, 50),
            expected_reads=(
                {"existence": 1, "listing": 1, "relation columns": 5},
                {"existence": 1, "listing": 1, "relation columns": 50},
            ),
        ),
        PerBuildCatalogReadTestCase(
            description="databricks",
            adapter_name="databricks",
            sizes=(5, 50),
            expected_reads=(
                {"existence": 1, "listing": 1, "relation columns": 5},
                {"existence": 1, "listing": 1, "relation columns": 50},
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_more_models_when_rebuilding_then_only_staging_column_reads_grow(
    test_case: PerBuildCatalogReadTestCase,
) -> None:
    measured: list[dict[str, int]] = []
    models: int
    for models in test_case.sizes:
        adapter: BaseAdapter = ADAPTERS[test_case.adapter_name]()
        catalog: ScriptedCatalog = chain_catalog(models=models)
        rebuild_tables(adapter=adapter, catalog=catalog, models=models)
        measured.append(catalog.catalog_reads())

    assert tuple(measured) == test_case.expected_reads


@pytest.mark.parametrize(
    "test_case",
    [
        MissingRelationColumnsTestCase(
            description="postgres", adapter_name="postgres", expected_error="does not exist"
        ),
        MissingRelationColumnsTestCase(
            description="sql server", adapter_name="sqlserver", expected_error="does not exist"
        ),
        MissingRelationColumnsTestCase(
            description="databricks", adapter_name="databricks", expected_error="does not exist"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_relation_dropped_outside_build_when_reading_its_columns_then_raises(
    test_case: MissingRelationColumnsTestCase,
) -> None:
    adapter: BaseAdapter = ADAPTERS[test_case.adapter_name]()
    catalog: ScriptedCatalog = ScriptedCatalog(tables=())

    with pytest.raises(Exception, match=test_case.expected_error):
        _ = adapter.existing_relation_columns(
            connection=catalog, database=DATABASE, schema=SCHEMA, name="orders_0__staging"
        )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
