"""Read and replay Unity Catalog grants onto a compatibility view or a rebuilt table."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.constants import OWNER_PRIVILEGE
from sqlbuild.adapter.contract.models import RelationGrant
from sqlbuild.adapter.contract.types import RelationType
from sqlbuild.adapter.type_system.main.normalize_relation_type import normalize_relation_type
from sqlbuild.adapters.databricks.constants import (
    DESCRIBE_DETAIL_ROW_WIDTH,
    DETAILED_TABLE_INFORMATION_MARKER,
)

_VIEW_PRIVILEGES: frozenset[str] = frozenset({"SELECT", "APPLY TAG", "ALL PRIVILEGES", "MANAGE"})
_OBJECT_TYPES: frozenset[str] = frozenset({"TABLE", "VIEW"})
_PRINCIPAL_COLUMN: int = 0
_ACTION_COLUMN: int = 1
_OBJECT_TYPE_COLUMN: int = 2
_OBJECT_KEYWORDS: dict[RelationType, str] = {RelationType.VIEW: "VIEW"}
_TABLE_OBJECT_TYPE: str = "TABLE"
_OWNER_LABEL: str = "owner"
_TYPE_LABEL: str = "type"
_VIEW_TYPES: frozenset[str] = frozenset({"VIEW", "MATERIALIZED_VIEW", "METRIC_VIEW"})


def databricks_relation_grants(rows: list[tuple[Any, ...]]) -> tuple[RelationGrant, ...]:
    """Keep privileges granted on the relation itself that also apply to a view."""

    return tuple(
        RelationGrant(
            privilege=str(row[_ACTION_COLUMN]).upper(), grantee=str(row[_PRINCIPAL_COLUMN])
        )
        for row in rows
        if str(row[_ACTION_COLUMN]).upper() in _VIEW_PRIVILEGES
        and str(row[_OBJECT_TYPE_COLUMN]).upper() in _OBJECT_TYPES
    )


def render_databricks_view_grants(
    *, grants: tuple[RelationGrant, ...], destination: str
) -> tuple[str, ...]:
    """Render Unity Catalog grants on ``destination``."""

    return tuple(
        f"GRANT {grant.privilege} ON VIEW {destination} TO "
        + "`"
        + (grant.grantee or "").replace("`", "``")
        + "`"
        for grant in grants
    )


def render_databricks_view_revokes(
    *, grants: tuple[RelationGrant, ...], destination: str
) -> tuple[str, ...]:
    """Render Unity Catalog grants to remove from ``destination``."""

    return tuple(
        f"REVOKE {grant.privilege} ON VIEW {destination} FROM "
        + "`"
        + (grant.grantee or "").replace("`", "``")
        + "`"
        for grant in grants
    )


def show_grants_object_kind(relation_type: str) -> str:
    """Return the SHOW GRANTS object keyword for a listed relation type."""

    return _OBJECT_KEYWORDS.get(normalize_relation_type(relation_type), "TABLE")


def databricks_table_grants(rows: list[tuple[Any, ...]]) -> tuple[RelationGrant, ...]:
    """Every privilege SHOW GRANTS lists as granted on the table itself, not inherited."""

    return tuple(
        RelationGrant(
            privilege=str(row[_ACTION_COLUMN]).upper(), grantee=str(row[_PRINCIPAL_COLUMN])
        )
        for row in rows
        if str(row[_OBJECT_TYPE_COLUMN]).upper() == _TABLE_OBJECT_TYPE
    )


def databricks_table_owner(rows: list[tuple[Any, ...]]) -> str | None:
    """The owner DESCRIBE TABLE EXTENDED names, "" when it names none, or None for no table."""

    labels: list[str] = [str(row[0]).strip().lower() if row else "" for row in rows]
    if DETAILED_TABLE_INFORMATION_MARKER not in labels:
        return None
    detail: dict[str, str] = {
        str(row[0]).strip().lower(): str(row[1]).strip()
        for row in rows[labels.index(DETAILED_TABLE_INFORMATION_MARKER) + 1 :]
        if len(row) >= DESCRIBE_DETAIL_ROW_WIDTH and row[1] is not None
    }
    if detail.get(_TYPE_LABEL, "").upper() in _VIEW_TYPES:
        return None
    return detail.get(_OWNER_LABEL, "")


def render_databricks_table_grants(
    *, grants: tuple[RelationGrant, ...], destination: str
) -> tuple[str, ...]:
    """Grant ``destination`` each privilege, then hand it to its owner."""

    return tuple(
        f"GRANT {grant.privilege} ON TABLE {destination} TO {_principal(grant.grantee)}"
        for grant in grants
        if grant.privilege != OWNER_PRIVILEGE
    ) + tuple(
        f"ALTER TABLE {destination} OWNER TO {_principal(grant.grantee)}"
        for grant in grants
        if grant.privilege == OWNER_PRIVILEGE
    )


def _principal(name: str | None) -> str:
    return "`" + (name or "").replace("`", "``") + "`"
