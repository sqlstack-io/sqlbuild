"""Read Snowflake grants and governance: what a view or rebuilt table keeps, and loads."""

from __future__ import annotations

import json
import re
from typing import Any

from sqlbuild.adapter.contract.constants import OWNER_PRIVILEGE
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.main.is_quoted_identifier import is_quoted_identifier
from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict, RelationGrant
from sqlbuild.adapter.contract.types import LoadPrivilege, RelationType
from sqlbuild.adapter.type_system.main.normalize_relation_type import normalize_relation_type
from sqlbuild.adapters.snowflake.constants import LOAD_CATALOG_SQL, ROLE_GRANTEE_TYPE
from sqlbuild.adapters.snowflake.models import SnowflakeLoadCatalog

_VIEW_PRIVILEGES: frozenset[str] = frozenset({"SELECT", "REFERENCES"})
_GRANTEE_KEYWORDS: dict[str, str] = {"ROLE": "ROLE", "DATABASE_ROLE": "DATABASE ROLE"}
_PRIVILEGE_COLUMN: int = 1
_GRANTED_TO_COLUMN: int = 4
_POLICY: re.Pattern[str] = re.compile(r"WITH ([A-Z]+(?: [A-Z]+)*?) POLICY (\S+?)(?=[\s,;)]|$)")
_TAG: re.Pattern[str] = re.compile(r"WITH TAG \(((?:[^)']|'(?:[^']|'')*')*)\)")
_HIDDEN_POLICY: str = "#unknown_policy"
_HIDDEN_TAG: str = "#UNKNOWN_TAG"
_GRANTEE_COLUMN: int = 5
_GRANT_OPTION_COLUMN: int = 6
_GRANT_OPTIONS: dict[str, bool] = {"true": True}
_OBJECT_KEYWORDS: dict[RelationType, str] = {RelationType.VIEW: "VIEW"}
_CREATES_TABLES: frozenset[str] = frozenset({"CREATE TABLE", "OWNERSHIP"})


def snowflake_relation_grants(rows: list[tuple[Any, ...]]) -> tuple[RelationGrant, ...]:
    """Keep SHOW GRANTS rows that apply to a view, skipping OWNERSHIP and shares."""

    return tuple(
        _row_grant(row=row, privilege=privilege, grantee_kind=keyword)
        for row, privilege, keyword in _decoded_rows(rows)
        if privilege in _VIEW_PRIVILEGES and keyword is not None
    )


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


def snowflake_table_grants(rows: list[tuple[Any, ...]]) -> tuple[RelationGrant, ...]:
    """Every privilege SHOW GRANTS lists on a table, OWNERSHIP included, granted to roles only."""

    refused: tuple[str, ...] = tuple(
        f"{privilege} is granted to {row[_GRANTED_TO_COLUMN]} {row[_GRANTEE_COLUMN]}"
        for row, privilege, keyword in _decoded_rows(rows)
        if keyword is None
    )
    if refused:
        raise AdapterUserError(
            message=f"{refused[0]}, which SQLBuild can only give back to a role or database role"
        )
    return tuple(
        _row_grant(row=row, privilege=privilege, grantee_kind=str(keyword))
        for row, privilege, keyword in _decoded_rows(rows)
    )


def _decoded_rows(
    rows: list[tuple[Any, ...]],
) -> tuple[tuple[tuple[Any, ...], str, str | None], ...]:
    """Each SHOW GRANTS row with its privilege and grantee keyword, None for non-role grantees."""

    return tuple(
        (
            row,
            str(row[_PRIVILEGE_COLUMN]).upper(),
            _GRANTEE_KEYWORDS.get(str(row[_GRANTED_TO_COLUMN]).upper()),
        )
        for row in rows
    )


def _row_grant(*, row: tuple[Any, ...], privilege: str, grantee_kind: str) -> RelationGrant:
    """One SHOW GRANTS row as a grant to a role or database role."""

    return RelationGrant(
        privilege=privilege,
        grantee=str(row[_GRANTEE_COLUMN]),
        grantable=_GRANT_OPTIONS.get(str(row[_GRANT_OPTION_COLUMN]).lower(), False),
        grantee_kind=grantee_kind,
    )


def render_snowflake_table_grants(
    *, grants: tuple[RelationGrant, ...], destination: str
) -> tuple[str, ...]:
    """Grant ``destination`` each privilege, then hand it to its owner keeping those grants."""

    return tuple(
        f"GRANT {grant.privilege} ON TABLE {destination} TO {grant.grantee_kind} "
        + _quoted_grantee(grant.grantee or "")
        + (" WITH GRANT OPTION" if grant.grantable else "")
        for grant in grants
        if grant.privilege != OWNER_PRIVILEGE
    ) + tuple(
        f"GRANT OWNERSHIP ON TABLE {destination} TO {grant.grantee_kind} "
        + _quoted_grantee(grant.grantee or "")
        + " COPY CURRENT GRANTS"
        for grant in grants
        if grant.privilege == OWNER_PRIVILEGE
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
    return tuple(
        (sql.format(info=information_schema, listed=listed), schemas if index else ())
        for index, sql in enumerate(LOAD_CATALOG_SQL)
    )


def load_catalog(*, rows: tuple[list[tuple[object, ...]], ...]) -> SnowflakeLoadCatalog:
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
        schemas={str(name): str(owner) for name, owner in schemas},
        tables={(str(schema), str(name)): str(owner) for schema, name, owner in tables},
        grants={key: tuple(listed) for key, listed in grants.items()},
        load_id_tables=frozenset((str(schema), str(name)) for schema, name in load_ids),
    )


def load_privilege_verdict(
    *, destination: LoadDestination, catalog: SnowflakeLoadCatalog
) -> LoadPrivilegeVerdict:
    """What `catalog` shows for certain the roles lack to load `destination`, else unchecked."""

    schema, table = catalog_name(destination.schema), catalog_name(destination.table)
    unchecked: LoadPrivilegeVerdict = LoadPrivilegeVerdict(destination=destination, checked=False)
    if schema not in catalog.schemas:
        return unchecked
    if (schema, table) not in catalog.tables:
        held, via_database_role = _held(catalog=catalog, key=(schema, ""))
        if catalog.schemas[schema] in catalog.roles or held & _CREATES_TABLES:
            return LoadPrivilegeVerdict(destination=destination)
        create: tuple[LoadPrivilege, str] = (LoadPrivilege.CREATE, f"schema {destination.schema}")
        if via_database_role:
            return unchecked
        return LoadPrivilegeVerdict(destination=destination, missing=(create,))
    if catalog.tables[(schema, table)] in catalog.roles:
        return LoadPrivilegeVerdict(destination=destination)
    needs: set[LoadPrivilege] = set(destination.needs - {LoadPrivilege.CREATE, LoadPrivilege.USAGE})
    if (schema, table) not in catalog.load_id_tables:
        needs.add(LoadPrivilege.OWNERSHIP)
    held, via_database_role = _held(catalog=catalog, key=(schema, table))
    missing: tuple[tuple[LoadPrivilege, str], ...] = tuple(
        (need, f"table {destination.schema}.{destination.table}")
        for need in sorted(needs)
        if need == LoadPrivilege.OWNERSHIP or need.value not in held
    )
    if missing and via_database_role:
        return unchecked
    return LoadPrivilegeVerdict(destination=destination, missing=missing)


def _held(*, catalog: SnowflakeLoadCatalog, key: tuple[str, str]) -> tuple[set[str], bool]:
    grants: tuple[tuple[str, str, str], ...] = catalog.grants.get(key, ())
    held: set[str] = {
        privilege
        for grantee, to, privilege in grants
        if to == ROLE_GRANTEE_TYPE and grantee in catalog.roles
    }
    return held, any(to != ROLE_GRANTEE_TYPE for _, to, _ in grants)


def catalog_name(name: str) -> str:
    """`name` as the catalog stores it: a quoted name exactly, an unquoted one in upper case."""

    return name[1:-1] if is_quoted_identifier(name) else name.upper()


def has_secondary_roles(*, value: object) -> bool:
    """Whether `CURRENT_SECONDARY_ROLES()` returned `value` naming a role `ENABLED_ROLES` misses."""

    if value is None:
        return False
    try:
        parsed: object = json.loads(str(value))
    except ValueError:
        return True
    return not isinstance(parsed, dict) or bool(parsed.get("roles") or parsed.get("value"))


def ddl_attachments(ddl: str) -> tuple[str, ...]:
    """Each policy and tag GET_DDL lists on the table or its columns, hidden ones included."""

    found: list[str] = []
    line: str
    for line in ddl.splitlines():
        where: str = f" on column {_column_name(line)}" if line.startswith("\t") else ""
        kind: str
        name: str
        for kind, name in _POLICY.findall(line):
            found.append(
                f"a {kind.lower()} policy{where} this role cannot see"
                if name.lower() == _HIDDEN_POLICY
                else f"{kind.lower()} policy {name}{where}"
            )
        tags: str
        for tags in _TAG.findall(line):
            found.append(
                f"tags{where} this role cannot see"
                if _HIDDEN_TAG in tags
                else f"tags ({tags}){where}"
            )
    return tuple(found)


def _column_name(line: str) -> str:
    """The column a GET_DDL column line defines, as it spells it."""

    text: str = line.strip()
    if text.startswith('"'):
        return text[: text.index('"', 1) + 1]
    return text.split(maxsplit=1)[0]
