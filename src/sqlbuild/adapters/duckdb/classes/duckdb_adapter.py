"""DuckDB adapter implementation."""

from __future__ import annotations

from typing import ClassVar

from sqlbuild.adapter.contract.classes.audit_results import AuditResultsMixin
from sqlbuild.adapter.contract.classes.comment_on import CommentOnMixin
from sqlbuild.adapter.contract.classes.consumption import ConsumptionMixin
from sqlbuild.adapter.contract.classes.duckdb_backed_adapter import DuckDbBackedAdapter
from sqlbuild.adapter.contract.classes.microbatch import MicrobatchMixin
from sqlbuild.adapter.contract.classes.observations import ObservationsMixin
from sqlbuild.adapter.contract.types import BuiltinAdapter


class DuckDbAdapter(
    CommentOnMixin,
    MicrobatchMixin,
    ConsumptionMixin,
    ObservationsMixin,
    AuditResultsMixin,
    DuckDbBackedAdapter,
):
    """DuckDB adapter allowing implicit main for targetless and named local targets."""

    adapter_name: ClassVar[str] = BuiltinAdapter.DUCKDB.value
    allows_implicit_managed_write_schema: ClassVar[bool] = True
    local_database_path_key: ClassVar[str | None] = "database"

    def supports_concurrent_microbatch_dml(self) -> bool:
        return True

    def render_create_microbatch_state_index_sqls(
        self, *, database: str | None, schema: str
    ) -> tuple[str, ...]:
        from sqlbuild._native import build_microbatch_create_index_sqls

        return build_microbatch_create_index_sqls(
            database=database,
            schema=schema,
            render_identifier=self.render_identifier,
            render_qualified_name=self.render_qualified_name,
        )
