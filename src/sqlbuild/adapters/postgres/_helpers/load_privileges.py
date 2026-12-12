"""What a Postgres role lacks to load each destination, from one catalog query."""

from __future__ import annotations

from sqlbuild.adapter.contract.classes.base_adapter import _quote_sql_string
from sqlbuild.adapter.contract.main.is_quoted_identifier import is_quoted_identifier
from sqlbuild.adapter.contract.models import LoadDestination, LoadPrivilegeVerdict
from sqlbuild.adapter.contract.types import LoadPrivilege

_REPLACE_GRANTS: frozenset[LoadPrivilege] = frozenset(
    {LoadPrivilege.SELECT, LoadPrivilege.INSERT, LoadPrivilege.DELETE}
)
_TABLE_GRANTS: tuple[LoadPrivilege, ...] = (
    LoadPrivilege.SELECT,
    LoadPrivilege.INSERT,
    LoadPrivilege.UPDATE,
    LoadPrivilege.DELETE,
)


def render_load_privileges_query(*, destinations: tuple[LoadDestination, ...]) -> str:
    """One row per destination, in order: database, found, CREATE, USAGE and table grants."""

    wanted: str = ", ".join(
        f"({ordinal}, {_quote_sql_string(_catalog_name(item.schema))}, "
        f"{_quote_sql_string(_catalog_name(item.table))})"
        for ordinal, item in enumerate(destinations)
    )
    grants: str = ", ".join(
        f"COALESCE(has_table_privilege(c.oid, '{grant.value}'), false)" for grant in _TABLE_GRANTS
    )
    return (
        f"WITH wanted(ordinal, schema_name, table_name) AS (VALUES {wanted}) "
        "SELECT current_database(), n.oid IS NOT NULL, c.oid IS NOT NULL, "
        "has_database_privilege(current_database(), 'CREATE'), "
        "COALESCE(has_schema_privilege(n.oid, 'USAGE'), false), "
        "COALESCE(has_schema_privilege(n.oid, 'CREATE'), false), "
        f"{grants} "
        "FROM wanted w "
        "LEFT JOIN LATERAL (SELECT oid FROM pg_catalog.pg_namespace "
        "WHERE nspname IN (w.schema_name, lower(w.schema_name)) "
        "ORDER BY nspname = w.schema_name DESC LIMIT 1) n ON true "
        "LEFT JOIN LATERAL (SELECT oid FROM pg_catalog.pg_class "
        "WHERE relnamespace = n.oid AND relkind IN ('r', 'p') "
        "AND relname IN (w.table_name, lower(w.table_name)) "
        "ORDER BY relname = w.table_name DESC LIMIT 1) c ON true "
        "ORDER BY w.ordinal"
    )


def load_privilege_verdict(
    *, destination: LoadDestination, row: tuple[object, ...]
) -> LoadPrivilegeVerdict:
    """What `row` says the role lacks; `replace` rewrites a kept table's rows, so needs grants."""

    database, schema_found, table_found, database_create, usage, schema_create = row[:6]
    granted: dict[LoadPrivilege, bool] = dict(zip(_TABLE_GRANTS, map(bool, row[6:]), strict=True))
    schema: str = destination.schema
    table: str = f"{schema}.{destination.table}"
    missing: list[tuple[LoadPrivilege, str]] = []
    if not schema_found:
        missing.extend([(LoadPrivilege.CREATE, f"database {database}")] * (not database_create))
        return LoadPrivilegeVerdict(destination=destination, missing=tuple(missing))
    missing.extend([(LoadPrivilege.USAGE, f"schema {schema}")] * (not usage))
    if not table_found:
        missing.extend([(LoadPrivilege.CREATE, f"schema {schema}")] * (not schema_create))
        return LoadPrivilegeVerdict(destination=destination, missing=tuple(missing))
    needs: frozenset[LoadPrivilege] = (
        destination.needs - {LoadPrivilege.OWNERSHIP} | _REPLACE_GRANTS
        if LoadPrivilege.OWNERSHIP in destination.needs
        else destination.needs
    )
    missing.extend(
        (need, f"table {table}") for need in sorted(needs & granted.keys()) if not granted[need]
    )
    return LoadPrivilegeVerdict(destination=destination, missing=tuple(missing))


def _catalog_name(name: str) -> str:
    return name[1:-1] if is_quoted_identifier(name) else name
