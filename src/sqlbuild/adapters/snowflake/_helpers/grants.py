"""Read Snowflake grants: replayed onto a compatibility view, and judged for loads."""

from __future__ import annotations

import json
from typing import Any

from sqlbuild.adapter.contract.main.is_quoted_identifier import is_quoted_identifier
from sqlbuild.adapter.contract.models import (
    LoadDestination,
    LoadPrivilegeVerdict,
    RelationGrant,
)
from sqlbuild.adapter.contract.types import LoadPrivilege, RelationType
from sqlbuild.adapter.type_system.main.normalize_relation_type import normalize_relation_type
from sqlbuild.adapters.snowflake.constants import ROLE_GRANTEE_TYPE
from sqlbuild.adapters.snowflake.models import SnowflakeLoadCatalog

_VIEW_PRIVILEGES: frozenset[str] = frozenset({"SELECT", "REFERENCES"})
_GRANTEE_KEYWORDS: dict[str, str] = {"ROLE": "ROLE", "DATABASE_ROLE": "DATABASE ROLE"}
_PRIVILEGE_COLUMN: int = 1
_GRANTED_TO_COLUMN: int = 4
_GRANTEE_COLUMN: int = 5
_GRANT_OPTION_COLUMN: int = 6
_GRANT_OPTIONS: dict[str, bool] = {"true": True}
_OBJECT_KEYWORDS: dict[RelationType, str] = {RelationType.VIEW: "VIEW"}
_LOAD_ID_COLUMN: str = "_SQLLOAD_LOAD_ID"
_TABLE_GRANTS: frozenset[LoadPrivilege] = frozenset(
    {LoadPrivilege.SELECT, LoadPrivilege.INSERT, LoadPrivilege.UPDATE, LoadPrivilege.DELETE}
)
_CREATES_TABLES: frozenset[str] = frozenset({"CREATE TABLE", "OWNERSHIP"})


def snowflake_relation_grants(rows: list[tuple[Any, ...]]) -> tuple[RelationGrant, ...]:
    """Keep SHOW GRANTS rows that apply to a view, skipping OWNERSHIP and shares."""

    grants: list[RelationGrant] = []
    row: tuple[Any, ...]
    for row in rows:
        privilege: str = str(row[_PRIVILEGE_COLUMN]).upper()
        keyword: str | None = _GRANTEE_KEYWORDS.get(str(row[_GRANTED_TO_COLUMN]).upper())
        if privilege not in _VIEW_PRIVILEGES or keyword is None:
            continue
        grants.append(
            RelationGrant(
                privilege=privilege,
                grantee=str(row[_GRANTEE_COLUMN]),
                grantable=_GRANT_OPTIONS.get(str(row[_GRANT_OPTION_COLUMN]).lower(), False),
                grantee_kind=keyword,
            )
        )
    return tuple(grants)


def render_snowflake_view_grants(
    *, grants: tuple[RelationGrant, ...], destination: str
) -> tuple[str, ...]:
    """Render role and database-role grants on ``destination``."""

    return tuple(
        f"GRANT {grant.privilege} ON VIEW {destination} TO {grant.grantee_kind} "
        + _quoted_grantee(grant.grantee or "")
        + (" WITH GRANT OPTION" if grant.grantable else "")
        for grant in grants
    )


def render_snowflake_view_revokes(
    *, grants: tuple[RelationGrant, ...], destination: str
) -> tuple[str, ...]:
    """Render role and database-role grants to remove from ``destination``."""

    return tuple(
        f"REVOKE {grant.privilege} ON VIEW {destination} FROM {grant.grantee_kind} "
        + _quoted_grantee(grant.grantee or "")
        for grant in grants
    )


def _quoted_grantee(grantee: str) -> str:
    return ".".join('"' + part.replace('"', '""') + '"' for part in grantee.split("."))


def show_grants_object_kind(relation_type: str) -> str:
    """Return the SHOW GRANTS object keyword for a listed relation type."""

    return _OBJECT_KEYWORDS.get(normalize_relation_type(relation_type), "TABLE")


def load_catalog_queries(
    *, information_schema: str, schemas: tuple[str, ...]
) -> tuple[tuple[str, tuple[str, ...]], ...]:
    """The reads behind a `SnowflakeLoadCatalog`, as `(sql, params)`, in `load_catalog` order."""

    listed: str = ", ".join(["%s"] * len(schemas))
    return (
        (f"SELECT ROLE_NAME FROM {information_schema}.ENABLED_ROLES", ()),
        (
            f"SELECT SCHEMA_NAME, SCHEMA_OWNER FROM {information_schema}.SCHEMATA "
            f"WHERE SCHEMA_NAME IN ({listed})",
            schemas,
        ),
        (
            f"SELECT TABLE_SCHEMA, TABLE_NAME, TABLE_OWNER FROM {information_schema}.TABLES "
            f"WHERE TABLE_SCHEMA IN ({listed}) AND TABLE_TYPE = 'BASE TABLE'",
            schemas,
        ),
        (
            "SELECT TABLE_SCHEMA, TABLE_NAME, GRANTEE, GRANTED_TO, PRIVILEGE_TYPE "
            f"FROM {information_schema}.TABLE_PRIVILEGES WHERE TABLE_SCHEMA IN ({listed})",
            schemas,
        ),
        (
            "SELECT OBJECT_NAME, GRANTEE, GRANTED_TO, PRIVILEGE_TYPE "
            f"FROM {information_schema}.OBJECT_PRIVILEGES "
            f"WHERE OBJECT_TYPE = 'SCHEMA' AND OBJECT_NAME IN ({listed})",
            schemas,
        ),
        (
            f"SELECT TABLE_SCHEMA, TABLE_NAME FROM {information_schema}.COLUMNS "
            f"WHERE TABLE_SCHEMA IN ({listed}) AND COLUMN_NAME = '{_LOAD_ID_COLUMN}'",
            schemas,
        ),
    )


def load_catalog(
    *, rows: tuple[list[tuple[object, ...]], ...], secondary_roles: bool
) -> SnowflakeLoadCatalog:
    """The catalog the rows of `load_catalog_queries` describe."""

    roles, schemas, tables, table_grants, schema_grants, load_ids = rows
    grants: dict[tuple[str, str], list[tuple[str, str, str]]] = {}
    for schema, table, grantee, granted_to, privilege in table_grants:
        grants.setdefault((str(schema), str(table)), []).append(
            (str(grantee), str(granted_to), str(privilege))
        )
    for schema, grantee, granted_to, privilege in schema_grants:
        grants.setdefault((str(schema), ""), []).append(
            (str(grantee), str(granted_to), str(privilege))
        )
    return SnowflakeLoadCatalog(
        roles=frozenset(str(row[0]) for row in roles),
        secondary_roles=secondary_roles,
        schemas={str(name): str(owner) for name, owner in schemas},
        tables={(str(schema), str(name)): str(owner) for schema, name, owner in tables},
        grants={key: tuple(listed) for key, listed in grants.items()},
        load_id_tables=frozenset((str(schema), str(name)) for schema, name in load_ids),
    )


def load_privilege_verdict(
    *, destination: LoadDestination, schema: str, table: str, catalog: SnowflakeLoadCatalog
) -> LoadPrivilegeVerdict:
    """What `catalog` shows for certain the roles lack to load `destination`, else unchecked."""

    unchecked: LoadPrivilegeVerdict = LoadPrivilegeVerdict(destination=destination, checked=False)
    if catalog.secondary_roles or schema not in catalog.schemas:
        return unchecked
    shown: str = f"{destination.schema}.{destination.table}"
    if (schema, table) not in catalog.tables:
        held, via_database_role = _held(catalog=catalog, key=(schema, ""))
        if catalog.schemas[schema] in catalog.roles or held & _CREATES_TABLES:
            return LoadPrivilegeVerdict(destination=destination)
        if via_database_role:
            return unchecked
        missing_create: tuple[LoadPrivilege, str] = (
            LoadPrivilege.CREATE,
            f"schema {destination.schema}",
        )
        return LoadPrivilegeVerdict(destination=destination, missing=(missing_create,))
    if catalog.tables[(schema, table)] in catalog.roles:
        return LoadPrivilegeVerdict(destination=destination)
    needs: set[LoadPrivilege] = set(destination.needs & (_TABLE_GRANTS | {LoadPrivilege.OWNERSHIP}))
    if (schema, table) not in catalog.load_id_tables:
        needs.add(LoadPrivilege.OWNERSHIP)
    held, via_database_role = _held(catalog=catalog, key=(schema, table))
    missing: tuple[tuple[LoadPrivilege, str], ...] = tuple(
        (need, f"table {shown}")
        for need in sorted(needs)
        if need == LoadPrivilege.OWNERSHIP or need.value not in held
    )
    if missing and via_database_role:
        return unchecked
    return LoadPrivilegeVerdict(destination=destination, missing=missing)


def _held(*, catalog: SnowflakeLoadCatalog, key: tuple[str, str]) -> tuple[set[str], bool]:
    held: set[str] = set()
    via_database_role: bool = False
    for grantee, granted_to, privilege in catalog.grants.get(key, ()):
        if granted_to != ROLE_GRANTEE_TYPE:
            via_database_role = True
        elif grantee in catalog.roles:
            held.add(privilege)
    return held, via_database_role


def catalog_name(name: str) -> str:
    """`name` as the catalog stores it: a quoted name exactly, an unquoted one in upper case."""

    if is_quoted_identifier(name):
        return name[1:-1]
    return name.upper()


def has_secondary_roles(*, value: object) -> bool:
    """Whether `CURRENT_SECONDARY_ROLES()` returned `value` naming a role `ENABLED_ROLES` misses."""

    if value is None:
        return False
    try:
        parsed: object = json.loads(str(value))
    except ValueError:
        return True
    if not isinstance(parsed, dict):
        return True
    return bool(parsed.get("roles")) or bool(parsed.get("value"))
