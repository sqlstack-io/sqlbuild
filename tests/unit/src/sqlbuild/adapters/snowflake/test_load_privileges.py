from __future__ import annotations

import dataclasses

import pytest

from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.adapter.contract.types import LoadPrivilege
from sqlbuild.adapters.snowflake._helpers.grants import (
    catalog_name,
    has_secondary_roles,
    load_catalog,
    load_privilege_verdict,
)
from sqlbuild.adapters.snowflake.models import SnowflakeLoadCatalog
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import (
    SnowflakeCatalogNameTestCase,
    SnowflakeLoadCatalogTestCase,
    SnowflakeLoadPrivilegeTestCase,
    SnowflakeSecondaryRolesTestCase,
)

_APPEND: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.SELECT, LoadPrivilege.INSERT})
_MERGE: frozenset[LoadPrivilege] = _APPEND | {LoadPrivilege.UPDATE, LoadPrivilege.DELETE}
_TABLE: tuple[str, str] = ("RAW", "EVENTS")
_LOADER_GRANTS: tuple[tuple[str, str, str], ...] = (
    ("TRANSFORMER", "ROLE", "SELECT"),
    ("TRANSFORMER", "ROLE", "INSERT"),
)
_EMPTY_ROWS: tuple[list[tuple[object, ...]], ...] = ([], [], [], [], [], [])
_CATALOG: SnowflakeLoadCatalog = SnowflakeLoadCatalog(
    roles=frozenset({"TRANSFORMER", "PUBLIC"}),
    secondary_roles=False,
    schemas={"RAW": "LOADER"},
    tables={_TABLE: "LOADER"},
    grants={_TABLE: _LOADER_GRANTS},
    load_id_tables=frozenset({_TABLE}),
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeLoadPrivilegeTestCase(
            description="an append with SELECT and INSERT on a table carrying the load id loads",
            needs=_APPEND,
            catalog=_CATALOG,
            expected_missing=(),
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="merge names the grants the role lacks",
            needs=_MERGE,
            catalog=_CATALOG,
            expected_missing=(
                (LoadPrivilege.DELETE, "table raw.events"),
                (LoadPrivilege.UPDATE, "table raw.events"),
            ),
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="a table without the load id column needs ownership, as SQLLoad alters it",
            needs=_APPEND,
            catalog=dataclasses.replace(_CATALOG, load_id_tables=frozenset()),
            expected_missing=((LoadPrivilege.OWNERSHIP, "table raw.events"),),
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="the owner through its role hierarchy needs no grant",
            needs=_MERGE | {LoadPrivilege.OWNERSHIP},
            catalog=dataclasses.replace(
                _CATALOG, roles=_CATALOG.roles | {"LOADER"}, load_id_tables=frozenset()
            ),
            expected_missing=(),
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="a grant to another role the session doesn't hold doesn't count",
            needs=_APPEND,
            catalog=dataclasses.replace(
                _CATALOG, grants={_TABLE: (("ANALYST", "ROLE", "INSERT"),)}
            ),
            expected_missing=(
                (LoadPrivilege.INSERT, "table raw.events"),
                (LoadPrivilege.SELECT, "table raw.events"),
            ),
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="a grant to a database role could hold what is missing, so it isn't checked",
            needs=_MERGE,
            catalog=dataclasses.replace(
                _CATALOG,
                grants={_TABLE: (*_LOADER_GRANTS, ("RAW_WRITER", "DATABASE_ROLE", "DELETE"))},
            ),
            expected_missing=(),
            expected_checked=False,
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="active secondary roles aren't in ENABLED_ROLES, so nothing is checked",
            needs=_MERGE,
            catalog=dataclasses.replace(_CATALOG, secondary_roles=True),
            expected_missing=(),
            expected_checked=False,
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="a schema the roles can't see may exist, so it isn't checked",
            needs=_APPEND,
            catalog=dataclasses.replace(_CATALOG, schemas={}, tables={}),
            expected_missing=(),
            expected_checked=False,
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="a new table needs CREATE TABLE on its schema",
            needs=_APPEND,
            catalog=dataclasses.replace(_CATALOG, tables={}),
            expected_missing=((LoadPrivilege.CREATE, "schema raw"),),
        ),
        SnowflakeLoadPrivilegeTestCase(
            description="a new table loads where the role may create tables",
            needs=_APPEND,
            catalog=dataclasses.replace(
                _CATALOG,
                tables={},
                grants={("RAW", ""): (("TRANSFORMER", "ROLE", "CREATE TABLE"),)},
            ),
            expected_missing=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_catalog_when_judging_a_load_then_only_certain_gaps_refuse_it(
    test_case: SnowflakeLoadPrivilegeTestCase,
) -> None:
    destination: LoadDestination = LoadDestination(
        database=None, schema="raw", table="events", needs=test_case.needs
    )
    verdict: LoadPrivilegeVerdict = load_privilege_verdict(
        destination=destination, schema="RAW", table="EVENTS", catalog=test_case.catalog
    )
    assert verdict == LoadPrivilegeVerdict(
        destination=destination,
        missing=test_case.expected_missing,
        checked=test_case.expected_checked,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeLoadCatalogTestCase(
            description="rows become roles, owners, grants by table and schema, and load id tables",
            rows=(
                [("TRANSFORMER",), ("PUBLIC",)],
                [("RAW", "LOADER")],
                [("RAW", "EVENTS", "LOADER")],
                [("RAW", "EVENTS", "TRANSFORMER", "ROLE", "INSERT")],
                [("RAW", "TRANSFORMER", "ROLE", "CREATE TABLE")],
                [("RAW", "EVENTS")],
            ),
            expected_catalog=SnowflakeLoadCatalog(
                roles=frozenset({"TRANSFORMER", "PUBLIC"}),
                secondary_roles=False,
                schemas={"RAW": "LOADER"},
                tables={_TABLE: "LOADER"},
                grants={
                    _TABLE: (("TRANSFORMER", "ROLE", "INSERT"),),
                    ("RAW", ""): (("TRANSFORMER", "ROLE", "CREATE TABLE"),),
                },
                load_id_tables=frozenset({_TABLE}),
            ),
        ),
        SnowflakeLoadCatalogTestCase(
            description="secondary roles in use are noted",
            rows=_EMPTY_ROWS,
            secondary_roles=True,
            expected_catalog=SnowflakeLoadCatalog(
                roles=frozenset(),
                secondary_roles=True,
                schemas={},
                tables={},
                grants={},
                load_id_tables=frozenset(),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_catalog_rows_when_reading_them_then_the_catalog_keeps_what_judging_needs(
    test_case: SnowflakeLoadCatalogTestCase,
) -> None:
    assert (
        load_catalog(rows=test_case.rows, secondary_roles=test_case.secondary_roles)
        == test_case.expected_catalog
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeCatalogNameTestCase(
            description="an unquoted name is stored in upper case",
            name="raw_events",
            expected_key="RAW_EVENTS",
        ),
        SnowflakeCatalogNameTestCase(
            description="a quoted name keeps its case",
            name='"Raw Events"',
            expected_key="Raw Events",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_destination_name_when_keying_it_then_it_matches_the_catalog(
    test_case: SnowflakeCatalogNameTestCase,
) -> None:
    assert catalog_name(test_case.name) == test_case.expected_key


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSecondaryRolesTestCase(
            description="no secondary roles",
            value='{"roles":"","value":""}',
            expected_secondary=False,
        ),
        SnowflakeSecondaryRolesTestCase(
            description="ALL secondary roles",
            value='{"roles":"LOADER","value":"ALL"}',
            expected_secondary=True,
        ),
        SnowflakeSecondaryRolesTestCase(
            description="an answer that isn't JSON is taken as secondary roles, leaving loads unchecked",
            value="ALL",
            expected_secondary=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_current_secondary_roles_when_reading_it_then_any_role_leaves_loads_unchecked(
    test_case: SnowflakeSecondaryRolesTestCase,
) -> None:
    assert has_secondary_roles(value=test_case.value) is test_case.expected_secondary
