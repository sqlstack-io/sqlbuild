from __future__ import annotations

from collections.abc import Callable, Iterator
from contextlib import AbstractContextManager, contextmanager, nullcontext
from pathlib import Path
from types import MappingProxyType, SimpleNamespace
from typing import Any, cast

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import (
    ColumnInfo,
    RelationInfo,
    RelationUsageReport,
    RetentionRequest,
)
from sqlbuild.adapter.contract.types import RetentionScope
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.bigquery.classes.bigquery_connection import _BigQueryConnection
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.runtime.execution_limits.classes.item_deadline import ItemDeadline
from sqlbuild.runtime.execution_limits.main.current_item_deadline import current_item_deadline
from sqlbuild.runtime.execution_limits.main.execution_deadline_scope import (
    execution_deadline_scope,
)
from sqlbuild.runtime.execution_limits.main.item_deadline_scope import item_deadline_scope
from sqlbuild.runtime.execution_limits.models import ItemTimeoutPolicy
from sqlbuild.runtime.execution_limits.types import ItemKind

USAGE_COLUMNS: tuple[str, ...] = ("object_name", "user_name", "query_count", "last_read_at")


def build_retention_request(*, desired_days: int) -> RetentionRequest:
    return RetentionRequest(
        request_id="target.prod",
        scope=RetentionScope.NAMESPACE,
        database="analytics-prod",
        schema="mart",
        desired_days=desired_days,
    )


class StubCursor:
    def __init__(
        self,
        row: tuple[object, ...] | None = None,
        rows: list[tuple[object, ...]] | None = None,
    ) -> None:
        self._row: tuple[object, ...] | None = row
        self._rows: list[tuple[object, ...]] = rows or []

    def fetchone(self) -> tuple[object, ...] | None:
        return self._row

    def fetchall(self) -> list[tuple[object, ...]]:
        return self._rows

    def close(self) -> None:
        return None


def fake_row_diff_describe_relation(
    connection: object,
    relation: str,
) -> tuple[ColumnInfo, ...]:
    del connection, relation
    return (
        ColumnInfo(name="id", type="INT64"),
        ColumnInfo(name="val", type="STRING"),
    )


def build_row_diff_execute(executed_sql: list[str]) -> Any:
    def fake_execute(connection: object, sql: str) -> StubCursor:
        del connection
        executed_sql.append(sql)
        rows_by_query_kind: dict[tuple[bool, bool], tuple[object, ...]] = {
            (True, False): (0,),
            (False, True): (0,),
            (False, False): (3, 3, 4, 1, 1, 1, 1, 1),
        }
        return StubCursor(
            row=rows_by_query_kind[("WHERE id IS NULL" in sql, "HAVING COUNT(*) > 1" in sql)]
        )

    return fake_execute


def build_sample_rows_execute() -> Any:
    def fake_execute(connection: object, sql: str) -> StubCursor:
        del connection
        cursors_by_query_kind: dict[tuple[bool, bool, bool], StubCursor] = {
            (True, False, False): StubCursor(row=(0,)),
            (False, True, False): StubCursor(row=(0,)),
            (False, False, True): StubCursor(rows=[(1,)]),
            (False, False, False): StubCursor(rows=[(1, "a", "x")]),
        }
        return cursors_by_query_kind[
            (
                "WHERE id IS NULL" in sql,
                "HAVING COUNT(*) > 1" in sql,
                "__right.id IS NULL" in sql,
            )
        ]

    return fake_execute


class FakeBigQuerySchemaField:
    def __init__(self, name: str) -> None:
        self.name: str = name


class FakeBigQueryRow:
    def __init__(self, values: tuple[object, ...]) -> None:
        self._values: tuple[object, ...] = values

    def values(self) -> tuple[object, ...]:
        return self._values


class FakeBigQueryRows:
    def __init__(self, *, columns: tuple[str, ...], rows: tuple[tuple[object, ...], ...]) -> None:
        self.schema: tuple[FakeBigQuerySchemaField, ...] = tuple(
            FakeBigQuerySchemaField(column) for column in columns
        )
        self._rows: tuple[FakeBigQueryRow, ...] = tuple(FakeBigQueryRow(row) for row in rows)

    def __iter__(self) -> Any:
        return iter(self._rows)


class FakeBigQueryJob:
    job_id: str = "job-current"

    def __init__(
        self,
        rows: FakeBigQueryRows,
        *,
        statement_type: str | None = "SELECT",
        num_dml_affected_rows: object | None = None,
    ) -> None:
        self._rows: FakeBigQueryRows = rows
        self.statement_type: str | None = statement_type
        self.num_dml_affected_rows: object | None = num_dml_affected_rows

    def result(self) -> FakeBigQueryRows:
        return self._rows


class FakeBigQueryFailingJob:
    job_id: str = "job-current"

    def __init__(self, error: Exception) -> None:
        self.error: Exception = error

    def result(self) -> FakeBigQueryRows:
        raise self.error


class FakeBigQueryDataset:
    def __init__(self, *, max_time_travel_hours: int) -> None:
        self.max_time_travel_hours: int = max_time_travel_hours


class FakeBigQueryClient:
    def __init__(
        self,
        *,
        rows: FakeBigQueryRows | None = None,
        statement_type: str | None = "SELECT",
        num_dml_affected_rows: object | None = None,
        dataset: object | None = None,
    ) -> None:
        self.rows: FakeBigQueryRows = rows or FakeBigQueryRows(columns=(), rows=())
        self.statement_type: str | None = statement_type
        self.num_dml_affected_rows: object | None = num_dml_affected_rows
        self.queries: list[tuple[str, str | None]] = []
        self.job_configs: list[Any] = []
        self.dataset_ids: list[str] = []
        self.dataset: object = dataset or object()

    def query(
        self, sql: str, *, location: str | None, job_config: Any = None
    ) -> FakeBigQueryJob | FakeBigQueryFailingJob:
        self.queries.append((sql, location))
        self.job_configs.append(job_config)
        return FakeBigQueryJob(
            self.rows,
            statement_type=self.statement_type,
            num_dml_affected_rows=self.num_dml_affected_rows,
        )

    def get_dataset(self, dataset_id: str) -> object:
        self.dataset_ids.append(dataset_id)
        return self.dataset


class FakeBigQueryFailingClient(FakeBigQueryClient):
    def __init__(self, *, query_error: Exception) -> None:
        super().__init__()
        self.query_error = query_error

    def query(
        self, sql: str, *, location: str | None, job_config: Any = None
    ) -> FakeBigQueryFailingJob:
        self.queries.append((sql, location))
        self.job_configs.append(job_config)
        return FakeBigQueryFailingJob(self.query_error)


class FakeBigQueryFirstQueryFailingClient(FakeBigQueryClient):
    """Client double whose first query fails with `first_error` and whose later queries succeed."""

    def __init__(self, *, first_error: Exception) -> None:
        super().__init__(statement_type="CREATE_TABLE_AS_SELECT")
        self.pending: list[FakeBigQueryJob | FakeBigQueryFailingJob] = [
            FakeBigQueryFailingJob(first_error)
        ]

    def query(
        self, sql: str, *, location: str | None, job_config: Any = None
    ) -> FakeBigQueryJob | FakeBigQueryFailingJob:
        self.queries.append((sql, location))
        self.job_configs.append(job_config)
        jobs: list[FakeBigQueryJob | FakeBigQueryFailingJob] = [
            *self.pending,
            FakeBigQueryJob(self.rows, statement_type=self.statement_type),
        ]
        self.pending = []
        return jobs[0]


class FakeBigQueryMissingDatasetClient(FakeBigQueryClient):
    def get_dataset(self, dataset_id: str) -> object:
        self.dataset_ids.append(dataset_id)
        raise FakeGoogleNotFound()


class FakeBigQueryFailingCreateMissingDatasetClient(FakeBigQueryFailingClient):
    """Client double whose queries fail with `query_error` and whose dataset doesn't exist."""

    def get_dataset(self, dataset_id: str) -> object:
        self.dataset_ids.append(dataset_id)
        raise FakeGoogleNotFound()


def build_failing_create_client(
    *, query_error: Exception, dataset_exists: bool
) -> FakeBigQueryFailingClient:
    client_classes: MappingProxyType[bool, type[FakeBigQueryFailingClient]] = MappingProxyType(
        {True: FakeBigQueryFailingClient, False: FakeBigQueryFailingCreateMissingDatasetClient}
    )
    return client_classes[dataset_exists](query_error=query_error)


def build_fake_bigquery_schema_client(*, missing_dataset: bool) -> FakeBigQueryClient:
    client_classes: MappingProxyType[bool, Callable[[], FakeBigQueryClient]] = MappingProxyType(
        {False: FakeBigQueryClient, True: FakeBigQueryMissingDatasetClient}
    )
    return client_classes[missing_dataset]()


class FakeGoogleNotFound(Exception):
    code: int = 404


class FakeBigQueryBadRequest(Exception):
    def __init__(self, message: str, *, errors: list[dict[str, object]]) -> None:
        super().__init__(message)
        self.errors: list[dict[str, object]] = errors


class FakeBigQueryJobClient(FakeBigQueryClient):
    """Client double accepting copy and load jobs, recording each job's config and dropped table.

    With `layouts_differ`, each table is clustered by its own name, so a copy drops its destination.
    Each table's IAM policy holds `bindings`, and the caller holds `permissions`.
    """

    def __init__(
        self,
        *,
        layouts_differ: bool = False,
        descriptions: dict[str, str] | None = None,
        bindings: tuple[dict[str, object], ...] = (),
        permissions: tuple[str, ...] = (),
    ) -> None:
        super().__init__()
        self.layouts_differ: bool = layouts_differ
        self.descriptions: dict[str, str] = descriptions or {}
        self.bindings: tuple[dict[str, object], ...] = bindings
        self.permissions: tuple[str, ...] = permissions
        self.job_configs: list[Any] = []
        self.deleted: list[str] = []
        self.updated: list[tuple[str | None, list[str]]] = []

    def get_table(self, name: str) -> SimpleNamespace:
        return SimpleNamespace(
            time_partitioning=None,
            range_partitioning=None,
            clustering_fields={False: None, True: [name]}[self.layouts_differ],
            description=self.descriptions.get(name),
            table_type="TABLE",
        )

    def get_iam_policy(self, name: str) -> SimpleNamespace:
        return SimpleNamespace(
            bindings={False: list(self.bindings), True: []}[name in self.deleted]
        )

    def test_iam_permissions(self, name: str, permissions: list[str]) -> dict[str, list[str]]:
        del name
        return {"permissions": list(filter(set(self.permissions).__contains__, permissions))}

    def update_table(self, table: SimpleNamespace, fields: list[str]) -> None:
        self.updated.append((table.description, fields))

    def delete_table(self, name: str, **kwargs: Any) -> None:
        del kwargs
        self.deleted.append(name)

    def copy_table(self, origin: str, destination: str, **kwargs: Any) -> FakeBigQueryJob:
        del origin, destination
        self.job_configs.append(kwargs["job_config"])
        return FakeBigQueryJob(self.rows)

    def load_table_from_file(self, file: Any, destination: str, **kwargs: Any) -> FakeBigQueryJob:
        del file, destination
        self.job_configs.append(kwargs["job_config"])
        return FakeBigQueryJob(self.rows)


class ExpiringProbeBigQueryJobClient(FakeBigQueryJobClient):
    """Job client whose table reads expire the current item's deadline mid-copy."""

    def get_table(self, name: str) -> SimpleNamespace:
        cast(ItemDeadline, current_item_deadline()).expire()
        return super().get_table(name)


class CountingColumnsBigQueryAdapter(BigQueryAdapter):
    """BigQuery adapter whose column reads are counted instead of sent."""

    def __init__(self) -> None:
        super().__init__()
        self.column_reads: dict[str, int] = {}

    def get_columns(
        self, *, connection: Any, database: str | None, schema: str | None, name: str
    ) -> tuple[ColumnInfo, ...]:
        del connection, database, schema
        self.column_reads[name] = self.column_reads.get(name, 0) + 1
        return (ColumnInfo(name="order_id", type="INT64"),)


def run_bigquery_job(
    *, operation: str, adapter: BigQueryAdapter, connection: Any, seed_path: Path
) -> None:
    """Run one BigQuery copy or load job between the orders relations: a staged replace, a seed
    load, or a SQLLoad Parquet load through a load session."""

    jobs: dict[str, Callable[[], None]] = {
        "copy": lambda: adapter.replace_table_from_relation(
            connection=connection,
            destination="example-project.marts.orders",
            origin="example-project.marts.orders__stage",
            statement_recorder=StatementRecorder(),
        ),
        "load": lambda: adapter.load_seed(
            connection=connection,
            destination="example-project.marts.orders",
            file_path=seed_path,
            columns=(ColumnInfo(name="order_id", type="INT64"),),
            statement_recorder=StatementRecorder(),
        ),
        "parquet": lambda: LoadSession(adapter=adapter, connection=connection).load_parquet(
            table=("example-project", "marts", "orders"), file=str(seed_path)
        ),
    }
    jobs[operation]()


class FakeBigQueryError(Exception):
    """A Google API error with an HTTP status code."""

    def __init__(self, message: str, code: int, reasons: tuple[str, ...] = ()) -> None:
        super().__init__(message)
        self.code: int = code
        self.errors: list[dict[str, str]] = [{"reason": reason} for reason in reasons]


class Forbidden(Exception):
    """Stands in for google.api_core.exceptions.Forbidden, matched by class name."""


class FakeUsageDataset:
    def __init__(self, location: str) -> None:
        self.location: str = location


class FakeUsageClient:
    """Answers dataset locations and JOBS reads, recording each read."""

    def __init__(
        self,
        *,
        project: str,
        dataset_locations: dict[str, str],
        rows: tuple[tuple[object, ...], ...] = (),
        errors: tuple[Exception, ...] = (),
    ) -> None:
        self.project: str = project
        self.dataset_locations: dict[str, str] = dataset_locations
        self.rows: tuple[tuple[object, ...], ...] = rows
        self.errors: tuple[Exception, ...] = errors
        self.queries: list[tuple[str, str, dict[str, object]]] = []

    def get_dataset(self, dataset_id: str) -> FakeUsageDataset:
        return FakeUsageDataset(self.dataset_locations[dataset_id])

    def query(self, sql: str, *, location: str, job_config: Any) -> FakeBigQueryJob:
        params: dict[str, object] = {
            parameter.name: getattr(parameter, "values", getattr(parameter, "value", None))
            for parameter in job_config.query_parameters
        }
        self.queries.append((sql, location, params))
        error: Exception
        for error in self.errors:
            raise error
        names: frozenset[object] = frozenset(cast(list[object], params["object_names"]))
        return FakeBigQueryJob(
            FakeBigQueryRows(
                columns=USAGE_COLUMNS,
                rows=tuple(filter(lambda row: row[0] in names, self.rows)),
            )
        )


def usage_relation(database: str | None, schema: str, name: str) -> RelationInfo:
    """A table relation for usage reads."""

    return RelationInfo(database=database, schema=schema, name=name, relation_type="table")


def read_bigquery_usage(
    *, client: FakeUsageClient, relations: tuple[RelationInfo, ...], window_seconds: int
) -> RelationUsageReport:
    """BigQuery's usage report for the relations from the fake client."""

    return BigQueryAdapter().relation_usage(
        connection=_BigQueryConnection(client=client, location=None),
        relations=relations,
        window_seconds=window_seconds,
    )


def queried_names(params: dict[str, object]) -> tuple[str, ...]:
    """The table names one recorded JOBS read asked about."""

    return tuple(cast(list[str], params["object_names"]))


def refusing_bigquery_client(message: str) -> FakeBigQueryFirstQueryFailingClient:
    """A client whose first query fails with a BigQuery `invalid` error carrying `message`."""

    return FakeBigQueryFirstQueryFailingClient(
        first_error=FakeBigQueryBadRequest(
            message, errors=[{"reason": "invalid", "message": message}]
        )
    )


def create_orders_table(client: FakeBigQueryFirstQueryFailingClient) -> None:
    """Create `shop.sales.orders`, clustered by product_id, through `client`."""

    BigQueryAdapter().create_table_as(
        connection=_BigQueryConnection(client=client, location="US"),
        destination="shop.sales.orders",
        sql="SELECT 1 AS order_id",
        config={"physical_storage": {"cluster_by": ["product_id"]}},
        statement_recorder=StatementRecorder(),
    )


@contextmanager
def _expired_item_limit() -> Iterator[None]:
    with item_deadline_scope(
        kind=ItemKind.MODEL,
        name="orders",
        policy=ItemTimeoutPolicy(limit="60s", seconds=60, source="test"),
        adapter=None,
        connection=None,
    ) as deadline:
        cast(ItemDeadline, deadline).expire()
        yield


JOB_LIMITS: dict[str, Callable[[], AbstractContextManager[object]]] = {
    "none": nullcontext,
    "build": lambda: execution_deadline_scope(
        max_duration_seconds=60, max_duration="60s", target_name="dev", remediation=None
    ),
    "item": lambda: item_deadline_scope(
        kind=ItemKind.MODEL,
        name="orders",
        policy=ItemTimeoutPolicy(limit="60s", seconds=60, source="test"),
        adapter=None,
        connection=None,
    ),
    "expired item": _expired_item_limit,
}
"""Each limit a job can run under: a 60-second build or item limit, an expired one, or none."""
