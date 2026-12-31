"""MotherDuck adapter implementation."""

from __future__ import annotations

from typing import Any, ClassVar
from urllib.parse import urlencode

from sqlbuild.adapter.contract.classes.audit_results import AuditResultsMixin
from sqlbuild.adapter.contract.classes.comment_on import CommentOnMixin
from sqlbuild.adapter.contract.classes.consumption import ConsumptionMixin
from sqlbuild.adapter.contract.classes.duckdb_backed_adapter import DuckDbBackedAdapter
from sqlbuild.adapter.contract.classes.microbatch import MicrobatchMixin
from sqlbuild.adapter.contract.classes.observations import ObservationsMixin
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapter.contract.types import BuiltinAdapter
from sqlbuild.adapters.motherduck.constants import (
    EMPTY_CONNECTION_VALUE,
    MOTHERDUCK_UNSUPPORTED_DUCKDB_HELP,
    MOTHERDUCK_UNSUPPORTED_DUCKDB_MARKER,
    URI_ADDITIONAL_PARAMETER_SEPARATOR,
    URI_QUERY_SEPARATOR,
)


class MotherDuckAdapter(
    CommentOnMixin,
    MicrobatchMixin,
    ConsumptionMixin,
    ObservationsMixin,
    AuditResultsMixin,
    DuckDbBackedAdapter,
):
    """MotherDuck adapter backed by DuckDB's MotherDuck connection support."""

    adapter_name: ClassVar[str] = BuiltinAdapter.MOTHERDUCK.value
    history_reads_wake_compute: ClassVar[bool] = True
    sql_analysis_dialect_name: ClassVar[str | None] = "duckdb"

    def cancel_run_statements(
        self,
        *,
        connection: Any,
        run_id: str,
        principal: str | None,
        untagged_statements: int,
    ) -> RunStatementsCancellation:
        """Fail closed: MotherDuck runs statements on its servers, which don't name their run."""

        del connection, principal, untagged_statements
        return RunStatementsCancellation(
            confirmed=False,
            reason=(
                f"can't confirm run {run_id}'s MotherDuck statements stopped: MotherDuck "
                "statements don't name the run that started them"
            ),
        )

    def render_source_expression_cast(
        self, *, expression: str, target_type: str, alias: str, source_type: str | None = None
    ) -> str:
        return f"CAST({expression} AS {target_type}) AS {alias}"

    def connect(self, config: dict[str, Any]) -> Any:
        """Open a MotherDuck connection using DuckDB's md: connection string."""

        self.remember_relative_file_root(config)
        if config.get("read_only", False) is not False:
            raise AdapterUserError(
                message="SQLBuild cannot enforce read_only on MotherDuck.",
                help="Set read_only = false only if you intend to allow writes.",
            )

        duckdb_config: dict[str, Any] = dict(config)
        duckdb_config["database"] = self._connection_database(config)

        import duckdb

        database: str = str(duckdb_config.get("database", ":memory:"))
        try:
            connection: duckdb.DuckDBPyConnection = duckdb.connect(database=database)
        except duckdb.Error as error:
            if MOTHERDUCK_UNSUPPORTED_DUCKDB_MARKER not in str(error):
                raise
            raise AdapterUserError(
                message=f"MotherDuck does not support DuckDB {duckdb.__version__} yet.",
                help=MOTHERDUCK_UNSUPPORTED_DUCKDB_HELP,
            ) from error
        self._set_utc_time_zone(connection)

        extensions: list[str] | tuple[str, ...] = duckdb_config.get("extensions", ())
        extension_name: str
        for extension_name in extensions:
            self.execute(connection=connection, sql=f"INSTALL '{extension_name}'")
            self.execute(connection=connection, sql=f"LOAD '{extension_name}'")

        settings: dict[str, object] = duckdb_config.get("settings", {})
        setting_key: str
        setting_value: object
        for setting_key, setting_value in settings.items():
            self.execute(connection=connection, sql=f"SET {setting_key} = '{setting_value}'")

        attach_entries: list[dict[str, object]] = duckdb_config.get("attach", [])
        attach_entry: dict[str, object]
        for attach_entry in attach_entries:
            self.execute(connection=connection, sql=self.duckdb_build_attach_sql(attach_entry))

        return connection

    def default_schema(self) -> str:
        """MotherDuck uses DuckDB's main schema by default."""

        return "main"

    def _connection_database(self, config: dict[str, Any]) -> str:
        raw_database: object | None = config.get("database")
        database: str = "md:" if raw_database is None else str(raw_database)
        if database == EMPTY_CONNECTION_VALUE:
            database = "md:"
        elif not database.startswith("md:"):
            database = f"md:{database}"

        token: object | None = config.get("token")
        if token is None or str(token) == EMPTY_CONNECTION_VALUE:
            return database

        separator: str = (
            URI_ADDITIONAL_PARAMETER_SEPARATOR
            if URI_QUERY_SEPARATOR in database
            else URI_QUERY_SEPARATOR
        )
        return f"{database}{separator}{urlencode({'motherduck_token': str(token)})}"
