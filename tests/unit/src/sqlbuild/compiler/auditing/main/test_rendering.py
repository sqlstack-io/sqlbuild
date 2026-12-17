"""Tests for audit SQL rendering with relation overrides."""

from __future__ import annotations

import re
from collections.abc import Callable
from typing import cast

import pytest

from sqlbuild._native import CompiledRelationLocation, SourceEntry, render_audit_sql
from sqlbuild.adapter.contract.types import BuiltinAdapter
from tests.unit.src.sqlbuild.compiler.auditing.main._test_types import (
    KeywordCallErrorTestCase,
    RenderAuditSqlTestCase,
)
from tests.unit.src.sqlbuild.compiler.auditing.main.helpers import (
    build_render_adapter,
    build_render_model_locations,
    build_render_seed_locations,
    build_render_source_map,
)


@pytest.mark.parametrize(
    "test_case",
    [
        RenderAuditSqlTestCase(
            description="resolves ref to qualified model name without overrides",
            unresolved_sql='SELECT id FROM __ref("orders") WHERE id IS NULL',
            model_locations={"orders": "staging.orders"},
            source_map_entries={},
            expected_sql_fragment="SELECT id FROM staging.orders WHERE id IS NULL",
        ),
        RenderAuditSqlTestCase(
            description="resolves source to qualified name",
            unresolved_sql='SELECT id FROM __source("raw_orders") WHERE id IS NULL',
            model_locations={},
            source_map_entries={"raw_orders": (None, "public", "orders")},
            expected_sql_fragment="SELECT id FROM public.orders WHERE id IS NULL",
        ),
        RenderAuditSqlTestCase(
            description="resolves source through adapter qualified name rendering",
            unresolved_sql='SELECT id FROM __source("raw_orders") WHERE id IS NULL',
            model_locations={},
            source_map_entries={"raw_orders": ("project-with-hyphens", "raw_dataset", "orders")},
            expected_sql_fragment=(
                "SELECT id FROM `project-with-hyphens.raw_dataset.orders` WHERE id IS NULL"
            ),
            adapter_name=BuiltinAdapter.BIGQUERY.value,
        ),
        RenderAuditSqlTestCase(
            description="override replaces ref instead of normal target",
            unresolved_sql='SELECT id FROM __ref("orders") WHERE id IS NULL',
            model_locations={"orders": "staging.orders"},
            source_map_entries={},
            relation_overrides={"orders": "staging.orders__staging"},
            expected_sql_fragment="SELECT id FROM staging.orders__staging WHERE id IS NULL",
        ),
        RenderAuditSqlTestCase(
            description="override applies only to matching ref",
            unresolved_sql=(
                'SELECT a.id FROM __ref("orders") a JOIN __ref("customers") b ON a.cid = b.id'
            ),
            model_locations={"orders": "staging.orders", "customers": "staging.customers"},
            source_map_entries={},
            relation_overrides={"orders": "staging.orders__delta"},
            expected_sql_fragment=(
                "SELECT a.id FROM staging.orders__delta a JOIN staging.customers b ON a.cid = b.id"
            ),
        ),
        RenderAuditSqlTestCase(
            description="source refs unaffected by relation overrides",
            unresolved_sql=(
                'SELECT a.id FROM __ref("orders") a JOIN __source("raw_orders") b ON a.id = b.id'
            ),
            model_locations={"orders": "staging.orders"},
            source_map_entries={"raw_orders": (None, "public", "orders")},
            relation_overrides={"orders": "staging.orders__staging"},
            expected_sql_fragment=(
                "SELECT a.id FROM staging.orders__staging a JOIN public.orders b ON a.id = b.id"
            ),
        ),
        RenderAuditSqlTestCase(
            description="unknown ref left as-is when no override",
            unresolved_sql='SELECT id FROM __ref("missing") WHERE id IS NULL',
            model_locations={},
            source_map_entries={},
            expected_sql_fragment='__ref("missing")',
        ),
        RenderAuditSqlTestCase(
            description="seed target resolved when no override",
            unresolved_sql='SELECT code FROM __ref("country_codes")',
            model_locations={},
            source_map_entries={},
            seed_locations={"country_codes": "main.country_codes"},
            expected_sql_fragment="SELECT code FROM main.country_codes",
        ),
        RenderAuditSqlTestCase(
            description="seed call resolves to qualified seed name",
            unresolved_sql='SELECT code FROM __seed("country_codes")',
            model_locations={},
            source_map_entries={},
            seed_locations={"country_codes": "main.country_codes"},
            expected_sql_fragment="SELECT code FROM main.country_codes",
        ),
        RenderAuditSqlTestCase(
            description="override takes precedence over seed target",
            unresolved_sql='SELECT code FROM __ref("country_codes")',
            model_locations={},
            source_map_entries={},
            seed_locations={"country_codes": "main.country_codes"},
            relation_overrides={"country_codes": "tmp.country_codes__staging"},
            expected_sql_fragment="SELECT code FROM tmp.country_codes__staging",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unresolved_sql_when_rendering_then_returns_expected(
    test_case: RenderAuditSqlTestCase,
) -> None:
    model_locations: dict[str, CompiledRelationLocation] = build_render_model_locations(
        test_case.model_locations
    )
    seed_locations: dict[str, CompiledRelationLocation] = build_render_seed_locations(
        test_case.seed_locations
    )
    source_map: dict[str, SourceEntry] = build_render_source_map(test_case.source_map_entries)
    result: str = render_audit_sql(
        unresolved_sql=test_case.unresolved_sql,
        model_locations=model_locations,
        seed_locations=seed_locations,
        source_map=source_map,
        adapter=build_render_adapter(test_case.adapter_name),
        relation_overrides=test_case.relation_overrides,
    )

    assert test_case.expected_sql_fragment in result


@pytest.mark.parametrize(
    "test_case",
    [
        KeywordCallErrorTestCase(
            description="refuses a call without keywords",
            arguments=(),
            keywords={},
            expected_message="render_audit_sql() missing required keyword-only arguments",
        ),
        KeywordCallErrorTestCase(
            description="ignores an unknown keyword and names the first missing one",
            arguments=(),
            keywords={"sql": "SELECT 1"},
            expected_message=(
                "render_audit_sql() missing 1 required keyword-only argument: 'unresolved_sql'"
            ),
        ),
        KeywordCallErrorTestCase(
            description="refuses positional arguments",
            arguments=("SELECT 1",),
            keywords={},
            expected_message="render_audit_sql() takes 0 positional arguments but 1 was given",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_bad_keywords_when_rendering_audit_sql_then_type_error_names_the_problem(
    test_case: KeywordCallErrorTestCase,
) -> None:
    entry: Callable[..., object] = cast("Callable[..., object]", render_audit_sql)
    with pytest.raises(TypeError, match=f"^{re.escape(test_case.expected_message)}$"):
        entry(*test_case.arguments, **test_case.keywords)
