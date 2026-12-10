"""The code a load node is refused with when its identity can't write its destination."""

from sqlbuild._native import SourceWriteStrategy
from sqlbuild.adapter.contract.types import LoadPrivilege

LOAD_PRIVILEGE_REFUSED_CODE: str = "N011"
WRITE_NEEDS: dict[SourceWriteStrategy | None, frozenset[LoadPrivilege]] = {
    None: frozenset({LoadPrivilege.SELECT, LoadPrivilege.INSERT}),
    SourceWriteStrategy.APPEND: frozenset({LoadPrivilege.SELECT, LoadPrivilege.INSERT}),
    SourceWriteStrategy.DELETE_INSERT: frozenset(
        {LoadPrivilege.SELECT, LoadPrivilege.INSERT, LoadPrivilege.DELETE}
    ),
    SourceWriteStrategy.MERGE: frozenset(
        {LoadPrivilege.SELECT, LoadPrivilege.INSERT, LoadPrivilege.UPDATE, LoadPrivilege.DELETE}
    ),
    SourceWriteStrategy.TABLE: frozenset({LoadPrivilege.OWNERSHIP}),
}
