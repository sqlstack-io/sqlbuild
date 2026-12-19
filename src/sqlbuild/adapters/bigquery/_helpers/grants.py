"""Read and replay BigQuery table and view IAM bindings."""

from __future__ import annotations

from collections.abc import Iterable, Mapping
from itertools import chain
from typing import Any

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import RelationGrant
from sqlbuild.adapters.bigquery.constants import (
    CONDITIONAL_GRANTEE_KIND,
    CONDITIONAL_ROLE_MARKER,
    DELETED_MEMBER_PREFIX,
    GRANTABLE_MEMBER_PREFIXES,
    SPECIAL_GROUP_MEMBERS,
)

_ROLE_COLUMN: int = 0
_GRANTEE_COLUMN: int = 1


def bigquery_relation_grants(rows: list[tuple[Any, ...]]) -> tuple[RelationGrant, ...]:
    """Decode OBJECT_PRIVILEGES role bindings."""

    return tuple(
        RelationGrant(privilege=str(row[_ROLE_COLUMN]), grantee=str(row[_GRANTEE_COLUMN]))
        for row in rows
    )


def bigquery_policy_grants(bindings: Iterable[Mapping[str, Any]]) -> tuple[RelationGrant, ...]:
    """IAM policy bindings as grants, without deleted members and with GRANT's member names."""

    return tuple(chain.from_iterable(_binding_grants(binding) for binding in bindings))


def _binding_grants(binding: Mapping[str, Any]) -> tuple[RelationGrant, ...]:
    """One binding's live members as grants of its role, in member order."""

    kind: str = CONDITIONAL_GRANTEE_KIND if binding.get("condition") else ""
    members: list[str] = sorted(map(str, binding.get("members", ())))
    return tuple(
        RelationGrant(
            privilege=str(binding["role"]),
            grantee=SPECIAL_GROUP_MEMBERS.get(member, member),
            grantee_kind=kind,
        )
        for member in members
        if not member.startswith(DELETED_MEMBER_PREFIX)
    )


def refuse_unreplayable_grants(grants: tuple[RelationGrant, ...]) -> None:
    """Fail before a replacement would drop a binding GRANT cannot give back."""

    for grant in grants:
        if (
            grant.grantee_kind == CONDITIONAL_GRANTEE_KIND
            or CONDITIONAL_ROLE_MARKER in grant.privilege
            or not (grant.grantee or "").startswith(GRANTABLE_MEMBER_PREFIXES)
        ):
            raise AdapterUserError(
                message=f"BigQuery GRANT cannot give back the binding of {grant.privilege} to "
                f"{grant.grantee}, so replacing the table would drop it; remove the binding, "
                "build again, then add it back"
            )


def render_bigquery_grants(
    *, grants: tuple[RelationGrant, ...], destination: str, kind: str
) -> tuple[str, ...]:
    """Render role bindings as DCL grants on the ``kind`` (TABLE or VIEW) ``destination``."""

    return tuple(
        f"GRANT `{grant.privilege.replace('`', '')}` ON {kind} {destination} "
        f'TO "{(grant.grantee or "").replace(chr(34), "")}"'
        for grant in grants
    )


def render_bigquery_view_revokes(
    *, grants: tuple[RelationGrant, ...], destination: str
) -> tuple[str, ...]:
    """Render role bindings to remove from ``destination``."""

    return tuple(
        f"REVOKE `{grant.privilege.replace('`', '')}` ON VIEW {destination} "
        f'FROM "{(grant.grantee or "").replace(chr(34), "")}"'
        for grant in grants
    )


def render_bigquery_view_move(
    *, origin: str, destination: str, definition: str, grants: tuple[str, ...]
) -> tuple[str, ...]:
    """Re-create a view under a new name with its grants, since BigQuery cannot rename views."""

    return (f"CREATE VIEW {destination} AS {definition}", *grants, f"DROP VIEW {origin}")
