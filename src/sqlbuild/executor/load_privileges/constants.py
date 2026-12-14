"""How a load node is refused when its identity can't write its destination."""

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
