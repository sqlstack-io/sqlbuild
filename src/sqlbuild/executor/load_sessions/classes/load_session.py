"""One SQLLoad session: a warehouse connection SQLLoad alone uses, in autocommit."""

from __future__ import annotations

import re
from collections.abc import Iterator
from contextlib import contextmanager
from contextvars import Context, copy_context
from pathlib import Path
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import QueryResult
from sqlbuild.executor.load_sessions.constants import (
    ARROW_BATCH_ROWS,
    ARROW_FILE,
    BIGQUERY_ADAPTER,
    CLICKHOUSE_ADAPTER,
    DATABRICKS_ADAPTER,
    DUCKDB_BACKED_ADAPTERS,
    POSTGRES_ADAPTER,
    SNOWFLAKE_ADAPTER,
)
from sqlbuild.executor.load_sessions.exceptions import LoadPrivilegeError, LoadSessionError
from sqlbuild.executor.load_sessions.main._privilege_failure import privilege_failure
from sqlbuild.runtime.query_tags.main.job_labels import job_labels

_ESCAPES: dict[str, str] = {"t": "\t", "n": "\n"}


class LoadSession:
    """Runs SQLLoad's statements on its own connection and answers its queries as text."""

    def __init__(
        self,
        *,
        adapter: BaseAdapter,
        connection: Any,
        connection_config: dict[str, object] | None = None,
        table: str | None = None,
    ) -> None:
        self._adapter: BaseAdapter = adapter
        self._connection: Any = connection
        self._connection_config: dict[str, object] = connection_config or {}
        self._table: str | None = table
        self._context: Context = copy_context()

    @contextmanager
    def _refusals(self, *, statement: str) -> Iterator[None]:
        """Restate a privilege refusal of `statement` for the load that sent it."""
        try:
            yield
        except Exception as error:
            refused: LoadPrivilegeError | None = privilege_failure(
                error=error,
                connection_config=self._connection_config,
                table=self._table,
                sql=statement,
            )
            if refused is None:
                raise
            raise refused from error

    def execute(self, *, statement: str) -> None:
        """Run one statement as written; SQLLoad sends its own BEGIN, COMMIT and ROLLBACK."""
        with self._refusals(statement=statement):
            self._context.copy().run(
                self._adapter.execute, connection=self._connection, sql=statement
            )

    def query_text(self, *, query: str) -> list[list[str | None]]:
        """Each row of `query`, every value as text and `None` for NULL."""
        return self.query_named(query=query)[1]

    def query_named(self, *, query: str) -> tuple[list[str], list[list[str | None]]]:
        """`query`'s column names and rows, every value as text and `None` for NULL."""
        with self._refusals(statement=query):
            result: QueryResult = self._context.copy().run(
                self._adapter.query, connection=self._connection, sql=query, limit=None
            )
        rows: list[list[str | None]] = []
        row: tuple[object, ...]
        for row in result.rows:
            rows.append([_text(value=value) for value in row])
        return list(result.columns), rows

    def execute_bound(self, *, statement: str, parameters: list[str]) -> None:
        """Run a DuckDB statement binding secret `parameters`, which no log or error shows."""
        if self._adapter.adapter_name not in DUCKDB_BACKED_ADAPTERS:
            raise LoadSessionError(f"a {self._adapter.adapter_name} session cannot bind parameters")
        try:
            _raw(connection=self._connection).execute(statement, parameters)
        except Exception as error:
            raise LoadSessionError(
                f"a bound statement failed: {type(error).__name__}: {statement}"
            ) from None

    def write_rows(self, *, statement: str, parameters: list[tuple[str, str]]) -> int:
        """The rows a ClickHouse `INSERT ... SELECT` wrote, its `param_<name>` values bound."""
        if self._adapter.adapter_name != CLICKHOUSE_ADAPTER:
            raise LoadSessionError(
                f"a {self._adapter.adapter_name} session cannot report written rows"
            )
        bound: dict[str, str] = {
            name.removeprefix("param_"): _unescaped(value) for name, value in parameters
        }
        with self._refusals(statement=statement):
            written: int = self._context.copy().run(
                _raw(connection=self._connection).written_rows,
                statement=statement,
                parameters=bound,
            )
        return written

    def bigquery_job(self, *, job: str) -> str:
        """The final resource, as JSON, of the BigQuery job `job`, a `jobs.insert` body."""
        with self._refusals(statement=job):
            return self._context.copy().run(_bigquery_job, connection=self._connection, job=job)

    def bigquery_table(self, *, table: tuple[str | None, str, str]) -> str | None:
        """`tables.get` for `table` as JSON, or `None` when it or its dataset is missing."""
        return self._context.copy().run(_bigquery_table, connection=self._connection, table=table)

    def copy_in(self, *, statement: str, data: bytes) -> None:
        """Run a Postgres `COPY ... FROM STDIN` or ClickHouse `INSERT` with `data` as input."""
        if self._adapter.adapter_name == CLICKHOUSE_ADAPTER:
            with self._refusals(statement=statement):
                self._context.copy().run(
                    _raw(connection=self._connection).insert_data, statement=statement, data=data
                )
            return
        if self._adapter.adapter_name != POSTGRES_ADAPTER:
            raise LoadSessionError(
                f"a {self._adapter.adapter_name} session cannot run COPY FROM STDIN"
            )
        raw: Any = _raw(connection=self._connection)
        with self._refusals(statement=statement), raw.cursor() as cursor:
            with cursor.copy(statement) as copy:
                copy.write(data)

    def load_parquet(self, *, table: tuple[str | None, str, str], file: str) -> None:
        """Append the Parquet file at `file` to `table`, `(database, schema, name)`."""
        with self._refusals(statement=f"load {file} into {'.'.join(filter(None, table))}"):
            self._load_parquet(table=table, file=file)

    def _load_parquet(self, *, table: tuple[str | None, str, str], file: str) -> None:
        if self._adapter.adapter_name == BIGQUERY_ADAPTER:
            self._context.copy().run(
                _load_bigquery, connection=self._connection, table=table, file=Path(file)
            )
            return
        if self._adapter.adapter_name == CLICKHOUSE_ADAPTER:
            self._context.copy().run(
                _load_clickhouse, connection=self._connection, table=table, file=Path(file)
            )
            return
        raise LoadSessionError(f"a {self._adapter.adapter_name} session cannot load Parquet files")

    def stage_files(self, *, stage: str, folder: str) -> None:
        """Download every file of Snowflake stage folder `stage` into the local folder `folder`."""
        if self._adapter.adapter_name != SNOWFLAKE_ADAPTER:
            raise LoadSessionError(
                f"a {self._adapter.adapter_name} session cannot download a stage's files"
            )
        location: str = Path(folder).as_posix().replace("\\", "\\\\").replace("'", "\\'")
        statement: str = f"GET {stage} 'file://{location}/'"
        with self._refusals(statement=statement):
            self._context.copy().run(
                self._adapter.execute, connection=self._connection, sql=statement
            )

    def query_arrow(self, *, query: str, folder: str) -> int | None:
        """Write `query`'s result to an Arrow file in `folder`; the client's row count, if any."""
        if self._adapter.adapter_name == BIGQUERY_ADAPTER:
            read: Any = _bigquery_arrow
        elif self._adapter.adapter_name == DATABRICKS_ADAPTER:
            read = _databricks_arrow
        else:
            raise LoadSessionError(
                f"a {self._adapter.adapter_name} session cannot read a query's result as Arrow"
            )
        with self._refusals(statement=query):
            rows: int | None = self._context.copy().run(
                read, connection=self._connection, query=query, file=Path(folder) / ARROW_FILE
            )
        return rows

    def remove_volume_directory(self, *, path: str) -> None:
        """Remove the empty Databricks volume folder `path`; a folder that holds anything stays."""
        if self._adapter.adapter_name != DATABRICKS_ADAPTER:
            raise LoadSessionError(
                f"a {self._adapter.adapter_name} session cannot remove a volume's folders"
            )
        with self._refusals(statement=f"remove volume folder {path}"):
            self._context.copy().run(self._connection.remove_volume_directory, path)

    def close(self) -> None:
        """Close the session's connection."""
        self._adapter.close(self._connection)


def _text(*, value: object) -> str | None:
    if value is None:
        return None
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, bytes):
        return value.decode()
    return str(value)


def _raw(*, connection: Any) -> Any:
    return getattr(connection, "raw_connection", connection)


def _load_bigquery(*, connection: Any, table: tuple[str | None, str, str], file: Path) -> None:
    from google.cloud import bigquery

    bigquery_connection: Any = _raw(connection=connection)
    database, schema, name = table
    project: str = database or bigquery_connection.client.project
    config: Any = bigquery.LoadJobConfig(
        source_format=bigquery.SourceFormat.PARQUET,
        write_disposition=bigquery.WriteDisposition.WRITE_APPEND,
        labels=job_labels(),
    )
    with file.open("rb") as handle:
        bigquery_connection.job_outcome(
            bigquery_connection.client.load_table_from_file(
                handle,
                f"{project}.{schema}.{name}",
                job_config=bigquery_connection.bounded_by_build_deadline(config),
                location=bigquery_connection.location,
            )
        )


def _bigquery_arrow(*, connection: Any, query: str, file: Path) -> int | None:
    """`query`'s rows, read through the Storage Read API, written to `file`; their count."""
    import pyarrow
    from google.cloud import bigquery, bigquery_storage

    bigquery_connection: Any = _raw(connection=connection)
    config: Any = bigquery_connection.bounded_by_build_deadline(
        bigquery.QueryJobConfig(labels=job_labels())
    )
    client: Any = bigquery_connection.client
    rows: Any = bigquery_connection.job_outcome(
        client.query(query, job_config=config, location=bigquery_connection.location)
    )
    with bigquery_storage.BigQueryReadClient(credentials=client._credentials) as storage:
        batches: Iterator[Any] = iter(rows.to_arrow_iterable(bqstorage_client=storage))
        first: Any = next(batches, None)
        schema: Any = first.schema if first is not None else pyarrow.schema([])
        with pyarrow.ipc.new_file(str(file), schema) as writer:
            if first is not None:
                writer.write_batch(first)
            for batch in batches:
                writer.write_batch(batch)
    total: int | None = rows.total_rows
    return total


def _databricks_arrow(*, connection: Any, query: str, file: Path) -> None:
    """`query`'s rows, fetched as Arrow over cloud fetch, written to `file`; it has no count."""
    import pyarrow

    cursor: Any = connection.execute(query)
    try:
        table: Any = cursor.fetchmany_arrow(ARROW_BATCH_ROWS)
        with pyarrow.ipc.new_file(str(file), table.schema) as writer:
            while table.num_rows:
                writer.write_table(table)
                table = cursor.fetchmany_arrow(ARROW_BATCH_ROWS)
    finally:
        cursor.close()


def _unescaped(value: str) -> str:
    """`value` as it was before SQLLoad escaped it; the client escapes it again, once."""

    return re.sub(r"\\(.)", lambda found: _ESCAPES.get(found[1], found[1]), value, flags=re.DOTALL)


def _bigquery_job(*, connection: Any, job: str) -> str:
    """The final resource of query job `job` (a `jobs.insert` body), errorResult kept."""
    import json

    from google.api_core.exceptions import Conflict, GoogleAPICallError
    from google.cloud import bigquery

    bigquery_connection: Any = _raw(connection=connection)
    resource: dict[str, Any] = json.loads(job)
    configuration: dict[str, Any] = resource.get("configuration", {})
    configuration.setdefault("labels", job_labels())
    dry_run: bool = bool(configuration.get("dryRun"))
    config: Any = bigquery.QueryJobConfig.from_api_repr(configuration)
    if not dry_run:
        config = bigquery_connection.bounded_by_build_deadline(config)
    job_id: str | None = resource.get("jobReference", {}).get("jobId")
    try:
        created: Any = bigquery_connection.client.query(
            configuration["query"]["query"],
            job_config=config,
            job_id=job_id,
            location=bigquery_connection.location,
        )
    except Conflict:
        created = bigquery_connection.client.get_job(job_id, location=bigquery_connection.location)
    if not dry_run:
        try:
            created.result()
        except GoogleAPICallError:
            if not (created._properties.get("status") or {}).get("errorResult"):
                raise
    return json.dumps(created._properties)


def _bigquery_table(*, connection: Any, table: tuple[str | None, str, str]) -> str | None:
    import json

    from google.api_core.exceptions import NotFound

    bigquery_connection: Any = _raw(connection=connection)
    database, schema, name = table
    project: str = database or bigquery_connection.client.project
    try:
        found: Any = bigquery_connection.client.get_table(f"{project}.{schema}.{name}")
    except NotFound:
        return None
    return json.dumps(found.to_api_repr())


def _load_clickhouse(*, connection: Any, table: tuple[str | None, str, str], file: Path) -> None:
    _, schema, name = table
    _raw(connection=connection).insert_parquet(
        table=f"`{schema}`.`{name}`", payload=file.read_bytes()
    )
