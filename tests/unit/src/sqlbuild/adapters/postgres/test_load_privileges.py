from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.adapter.contract.types import LoadPrivilege
from sqlbuild.adapters.postgres._helpers.load_privileges import load_privilege_verdict
from tests.unit.src.sqlbuild.adapters.postgres._test_types import LoadPrivilegeVerdictTestCase

_APPEND: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.SELECT, LoadPrivilege.INSERT})
_MERGE: frozenset[LoadPrivilege] = _APPEND | {LoadPrivilege.UPDATE}


@pytest.mark.parametrize(
    "test_case",
    [
        LoadPrivilegeVerdictTestCase(
            description="an existing table with every grant but no ownership loads by append",
            needs=_APPEND,
            row=("db", True, True, False, True, False, True, True, True, True),
            expected_missing=(),
        ),
        LoadPrivilegeVerdictTestCase(
            description="merge needs UPDATE, but not DELETE on the table it loads",
            needs=_MERGE,
            row=("db", True, True, False, True, False, True, True, False, False),
            expected_missing=((LoadPrivilege.UPDATE, "table raw.events"),),
        ),
        LoadPrivilegeVerdictTestCase(
            description="replace rewrites the kept table's rows, so grants do without ownership",
            needs=frozenset({LoadPrivilege.OWNERSHIP}),
            row=("db", True, True, True, True, True, True, True, True, True),
            expected_missing=(),
        ),
        LoadPrivilegeVerdictTestCase(
            description="replace without DELETE names DELETE, not ownership",
            needs=frozenset({LoadPrivilege.OWNERSHIP}),
            row=("db", True, True, True, True, True, True, True, True, False),
            expected_missing=((LoadPrivilege.DELETE, "table raw.events"),),
        ),
        LoadPrivilegeVerdictTestCase(
            description="a missing table needs CREATE on its schema, not the table's grants",
            needs=_MERGE,
            row=("db", True, False, True, True, False, False, False, False, False),
            expected_missing=((LoadPrivilege.CREATE, "schema raw"),),
        ),
        LoadPrivilegeVerdictTestCase(
            description="a missing schema needs CREATE on the database only",
            needs=_APPEND,
            row=("db", False, False, False, False, False, False, False, False, False),
            expected_missing=((LoadPrivilege.CREATE, "database db"),),
        ),
        LoadPrivilegeVerdictTestCase(
            description="a schema without USAGE is reported before the table's grants",
            needs=_APPEND,
            row=("db", True, True, True, False, True, False, True, True, True),
            expected_missing=(
                (LoadPrivilege.USAGE, "schema raw"),
                (LoadPrivilege.SELECT, "table raw.events"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_catalog_row_when_judging_a_load_then_it_names_only_what_is_missing(
    test_case: LoadPrivilegeVerdictTestCase,
) -> None:
    destination: LoadDestination = LoadDestination(
        database=None, schema="raw", table="events", needs=test_case.needs
    )
    assert load_privilege_verdict(destination=destination, row=test_case.row) == (
        LoadPrivilegeVerdict(destination=destination, missing=test_case.expected_missing)
    )
