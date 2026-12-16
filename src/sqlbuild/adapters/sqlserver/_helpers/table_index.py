"""The index a new SQL Server table gets from its `sqlserver (index ...)` block."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.main.layout_items import layout_items
from sqlbuild.adapters.sqlserver.constants import (
    COLUMNSTORE_INDEX,
    COLUMNSTORE_INDEX_NAME,
    COLUMNSTORE_REFUSAL_CODE,
    COLUMNSTORE_REFUSAL_ERRORS,
    HEAP_INDEX,
    TABLE_INDEX_KEY,
)


def table_index(config: dict[str, Any]) -> str:
    """The connection's `table_index`: the index of model tables whose block sets none."""

    configured: object = config.get(TABLE_INDEX_KEY)
    if not configured:
        return COLUMNSTORE_INDEX
    if configured in (COLUMNSTORE_INDEX, HEAP_INDEX):
        return str(configured)
    raise AdapterUserError(
        message=f"SQL Server connection setting table_index must be '{COLUMNSTORE_INDEX}' or "
        f"'{HEAP_INDEX}', not {configured!r}",
        help="set a clustered index on columns in the model's sqlserver (index [...]) block",
    )


def table_index_sql(
    *, destination: str, index: object, render_identifier: Callable[[str], str]
) -> tuple[str, ...]:
    """The index statement, which drops the new table again when the server refuses the index."""

    if index == HEAP_INDEX:
        return ()
    if index == COLUMNSTORE_INDEX:
        create: str = (
            f"CREATE CLUSTERED COLUMNSTORE INDEX {COLUMNSTORE_INDEX_NAME} ON {destination}"
        )
    else:
        columns: str = ", ".join(
            render_identifier(column.strip("`")) for column in layout_items(index)
        )
        create = f"CREATE CLUSTERED INDEX sqb_clustered ON {destination} ({columns})"
    return (f"BEGIN TRY {create} END TRY BEGIN CATCH DROP TABLE {destination}; THROW; END CATCH",)


def copied_index_sql(*, origin: str, destination: str) -> str:
    """The batch giving a copied table the origin's clustered columnstore or rowstore index."""

    origin_name: str = origin.replace("'", "''")
    escaped_destination: str = destination.replace("'", "''")
    return (
        "DECLARE @kind TINYINT = (SELECT type FROM sys.indexes "
        f"WHERE object_id = OBJECT_ID(N'{origin_name}') AND index_id = 1); "
        f"IF @kind = 5 CREATE CLUSTERED COLUMNSTORE INDEX {COLUMNSTORE_INDEX_NAME} "
        f"ON {destination}; "
        "IF @kind = 1 BEGIN DECLARE @columns NVARCHAR(MAX) = (SELECT STRING_AGG("
        "QUOTENAME(c.name), N', ') WITHIN GROUP (ORDER BY ic.key_ordinal) "
        "FROM sys.index_columns AS ic JOIN sys.columns AS c "
        "ON c.object_id = ic.object_id AND c.column_id = ic.column_id "
        f"WHERE ic.object_id = OBJECT_ID(N'{origin_name}') AND ic.index_id = 1 "
        "AND ic.key_ordinal > 0); "
        f"EXEC (N'CREATE CLUSTERED INDEX sqb_clustered ON {escaped_destination} (' "
        "+ @columns + N')'); END"
    )


def columnstore_refusal(*, error: BaseException, sql: str) -> AdapterUserError | None:
    """The clear error for a server, tier or column type that cannot take a columnstore index."""

    if COLUMNSTORE_INDEX_NAME not in sql:
        return None
    link: object
    for link in (error, error.__cause__, getattr(error, "original_error", None)):
        args: tuple[object, ...] = tuple(getattr(link, "args", ()))
        if args[:1] and args[0] in COLUMNSTORE_REFUSAL_ERRORS:
            return AdapterUserError(
                message="SQL Server refused the clustered columnstore index: "
                + _text(args[1] if len(args) > 1 else ""),
                code=COLUMNSTORE_REFUSAL_CODE,
                help="set sqlserver (index 'heap') on the model, table_index = 'heap' on its "
                "connection, or a clustered index on its columns such as "
                "sqlserver (index [order_id])",
            )
    return None


def _text(value: object) -> str:
    raw: str = value.decode(errors="replace") if isinstance(value, bytes) else str(value)
    return raw.split("DB-Lib error message")[0].strip()
