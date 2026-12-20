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
SINK_WRITE_NEEDS: dict[str | None, frozenset[LoadPrivilege]] = {
    None: frozenset({LoadPrivilege.INSERT}),
    "append": frozenset({LoadPrivilege.INSERT}),
    "replace": frozenset({LoadPrivilege.INSERT, LoadPrivilege.DELETE}),
    "merge": frozenset({LoadPrivilege.INSERT, LoadPrivilege.UPDATE}),
    "delete_insert": WRITE_NEEDS[SourceWriteStrategy.DELETE_INSERT],
}
