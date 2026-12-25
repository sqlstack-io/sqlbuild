"""Map Snowflake SHOW TABLES and SHOW VIEWS rows onto INFORMATION_SCHEMA relation semantics."""

from __future__ import annotations

import re
from collections.abc import Mapping

from sqlbuild._native import stored_column_name
from sqlbuild.adapter.contract.constants import QUOTED_IDENTIFIER_DELIMITER
from sqlbuild.adapter.contract.models import RelationInfo
from sqlbuild.adapter.contract.types import BuiltinAdapter
from sqlbuild.adapter.relations.main.relation_age_timestamp import relation_age_timestamp_utc
from sqlbuild.adapter.relations.models import ListedRelation

_BARE_NAME: re.Pattern[str] = re.compile(r"[a-z_][a-z0-9_$]*")
_MISSING_OBJECT_ERRNOS: frozenset[int] = frozenset({2003, 2043})
_MISSING_OBJECT_MESSAGES: tuple[str, ...] = (
    "does not exist or not authorized",
    "object does not exist, or operation cannot be performed",
)
_TRUE_FLAGS: frozenset[str] = frozenset({"Y", "YES", "TRUE"})
_TRANSIENT_KIND: str = "TRANSIENT"
_TEMPORARY_KIND: str = "TEMPORARY"


def listed_relation_from_show_table(
    *, row: Mapping[str, object], database: str | None
) -> ListedRelation:
    """Translate one SHOW TABLES row into the relation INFORMATION_SCHEMA.TABLES would list."""

    kind: str = str(row.get("kind") or "").upper()
    relation_type: str = "base table"
    if _flag(row.get("is_external")):
        relation_type = "external table"
    elif kind == _TEMPORARY_KIND:
        relation_type = "temporary table"
    elif _flag(row.get("is_event")):
        relation_type = "event table"
    return _listed_relation(
        row=row,
        database=database,
        relation_type=relation_type,
        is_transient=kind == _TRANSIENT_KIND,
        retention_days=_retention_days(row.get("retention_time")),
    )


def listed_relation_from_show_view(
    *, row: Mapping[str, object], database: str | None
) -> ListedRelation:
    """Translate one SHOW VIEWS row into the relation INFORMATION_SCHEMA.TABLES would list."""

    return _listed_relation(
        row=row,
        database=database,
        relation_type="materialized view" if _flag(row.get("is_materialized")) else "view",
        is_transient=None,
        retention_days=None,
    )


def is_missing_object_error(error: Exception) -> bool:
    """Return whether SHOW failed because an object is absent or invisible to the role."""

    message: str = str(error).lower()
    return getattr(error, "errno", None) in _MISSING_OBJECT_ERRNOS or any(
        marker in message for marker in _MISSING_OBJECT_MESSAGES
    )


def show_like_pattern(stored_name: str) -> str:
    """Quote a stored name as a SHOW LIKE literal; ``_`` matches neighbours, so compare exactly."""

    return stored_name.replace("'", "''")


def show_like_exact_pattern(stored_name: str) -> str:
    """Quote a stored name as a SHOW LIKE literal whose ``_`` and ``%`` match only themselves."""

    return show_like_pattern(stored_name).replace("_", "\\\\_").replace("%", "\\\\%")


def _listed_relation(
    *,
    row: Mapping[str, object],
    database: str | None,
    relation_type: str,
    is_transient: bool | None,
    retention_days: int | None,
) -> ListedRelation:
    stored_name: str = str(row["name"])
    return ListedRelation(
        stored_name=stored_name,
        relation=RelationInfo(
            database=database,
            schema=str(row["schema_name"]).lower(),
            name=written_name_part(dialect=BuiltinAdapter.SNOWFLAKE.value, stored=stored_name),
            relation_type=relation_type,
            is_transient=is_transient,
            created_at=relation_age_timestamp_utc(row.get("created_on")),
            last_altered_at=None,
            retention_days=retention_days,
        ),
    )


def _flag(value: object) -> bool:
    if isinstance(value, bool):
        return value
    return str(value or "").strip().upper() in _TRUE_FLAGS


def _retention_days(value: object) -> int | None:
    text: str = str(value if value is not None else "").strip()
    return int(text) if text.lstrip("-").isdigit() else None


def written_name_part(*, dialect: str | None, stored: str) -> str:
    """`stored` in lower case when an unquoted name stores as it, else in double quotes."""

    folded: str = stored.lower()
    if _BARE_NAME.fullmatch(folded) and stored_column_name(dialect, folded, False) == stored:
        return folded
    return f"{QUOTED_IDENTIFIER_DELIMITER}{stored}{QUOTED_IDENTIFIER_DELIMITER}"
