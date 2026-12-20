"""How a load or sink node is refused when its identity can't write its destination."""

from sqlbuild._native import SourceWriteStrategy
from sqlbuild.adapter.contract.types import LoadPrivilege

LOAD_PRIVILEGE_REFUSED_CODE: str = "N011"
LOAD_PRIVILEGE_REFUSED_HELP: str = (
    "Loads write through the target's `loader_connection`, or its `connection` when it "
    "sets none. Grant the missing privileges, or set `loader_connection` to a connection "
    "whose role can write these tables."
)
APPEND_NEEDS: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.SELECT, LoadPrivilege.INSERT})
WRITE_NEEDS: dict[SourceWriteStrategy | None, frozenset[LoadPrivilege]] = {
    None: APPEND_NEEDS,
    SourceWriteStrategy.APPEND: APPEND_NEEDS,
    SourceWriteStrategy.DELETE_INSERT: APPEND_NEEDS | {LoadPrivilege.DELETE},
    SourceWriteStrategy.MERGE: APPEND_NEEDS | {LoadPrivilege.UPDATE},
    SourceWriteStrategy.TABLE: frozenset({LoadPrivilege.OWNERSHIP}),
}
SINK_PRIVILEGE_REFUSED_HELP: str = (
    "Sinks write through the connection their target's `[targets.<target>.sinks.<sink>]` "
    "table names. Grant the missing privileges, or name a connection whose role can write "
    "this table."
)
POSTGRES_SINK_KIND: str = "postgres"
SNOWFLAKE_SINK_KIND: str = "snowflake"
SINK_RELOAD_NEEDS: dict[str, frozenset[LoadPrivilege]] = {
    POSTGRES_SINK_KIND: frozenset({LoadPrivilege.INSERT, LoadPrivilege.DELETE}),
    SNOWFLAKE_SINK_KIND: frozenset({LoadPrivilege.OWNERSHIP}),
}
SINK_WRITE_NEEDS: dict[tuple[str, str], frozenset[LoadPrivilege]] = {
    (POSTGRES_SINK_KIND, "append"): frozenset({LoadPrivilege.INSERT}),
    (POSTGRES_SINK_KIND, "replace"): frozenset({LoadPrivilege.INSERT, LoadPrivilege.DELETE}),
    (POSTGRES_SINK_KIND, "merge"): frozenset(
        {LoadPrivilege.SELECT, LoadPrivilege.INSERT, LoadPrivilege.UPDATE}
    ),
    (POSTGRES_SINK_KIND, "delete_insert"): WRITE_NEEDS[SourceWriteStrategy.DELETE_INSERT],
    (SNOWFLAKE_SINK_KIND, "append"): frozenset({LoadPrivilege.INSERT}),
    (SNOWFLAKE_SINK_KIND, "replace"): frozenset({LoadPrivilege.OWNERSHIP}),
}
CURSOR_NEEDS: frozenset[LoadPrivilege] = frozenset({LoadPrivilege.SELECT})
