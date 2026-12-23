"""Pinned query-shape and migration-fingerprint-v2 evidence for structured expressions."""

from __future__ import annotations

import hashlib

import pytest

from sqlbuild._native import (
    QueryShape,
    build_migration_fingerprint,
    parse_query_shape,
)
from tests.unit.src.sqlbuild.compiler.planner._helpers.migrations._test_types import (
    StoredProjectionTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        StoredProjectionTestCase(
            description="CASE branches report the columns they read",
            query_sql='SELECT CASE WHEN amount > 1 THEN amount ELSE 0 END AS total FROM __ref("orders")',
            expected_references=frozenset({"amount"}),
            expected_expression_hash="bcc70d11ef84c4f5ac85e15c75e2618bf2876a0f6278caadeee51d5c55178e3c",
            expected_fingerprint="59cea76d71e416ba381d3cd4bf27948e75fd427cdf3646098bef64e0fe0938b5",
        ),
        StoredProjectionTestCase(
            description="struct fields report the columns they read",
            query_sql="SELECT {'total': amount} AS details FROM __ref(\"orders\")",
            expected_references=frozenset({"amount"}),
            expected_expression_hash="3a22ac99b89b0c03c4d31dffeabe74f173ebf1c7bf374ae46e392eec276927ab",
            expected_fingerprint="e38ba2d18aaa5e73094ec4f0dac9ee84458ff268cc49c29f500ea709278126c8",
        ),
        StoredProjectionTestCase(
            description="decode references retain their expression identity",
            query_sql='SELECT DECODE(amount, 1, 2, 0) AS total FROM __ref("orders")',
            expected_references=frozenset({"amount"}),
            expected_expression_hash="e82a713c863a519d1fe96d9e315294468aa5a8955314c83badb7ca697cb2b244",
            expected_fingerprint="c0e5518cb5b24057fffddc6376f8e4e56c8c6f3182a40f17cdc422bcf3a8474c",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_structured_expression_when_proving_migration_then_preserves_recorded_identity(
    test_case: StoredProjectionTestCase,
) -> None:
    shape: QueryShape | None = parse_query_shape(query_sql=test_case.query_sql, dialect="duckdb")
    assert shape is not None
    assert shape.projections[0].references == test_case.expected_references
    assert (
        hashlib.sha256(shape.projections[0].expression.encode()).hexdigest()
        == test_case.expected_expression_hash
    )
    assert (
        build_migration_fingerprint(
            query_sql=test_case.query_sql,
            metadata_json="{}",
            ref_identities={},
            dialect="duckdb",
        )
        == test_case.expected_fingerprint
    )


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
