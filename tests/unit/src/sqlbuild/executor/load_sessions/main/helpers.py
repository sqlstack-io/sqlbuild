from __future__ import annotations

import json
import re
import threading
from collections.abc import Iterator
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import unquote, urlparse

from sqlbuild._native import resolve_adapter, run_sqlload_project, sqlload_memory_budget
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import QueryResult
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from sqlbuild.executor.load_sessions.main.open_load_session import open_load_session


def load_errors(*, project: str, adapter: BaseAdapter, base_connection: Any) -> list[str | None]:
    """Load `project` into the DuckDB database of `base_connection`: each table's error."""

    def opener() -> LoadSession:
        return open_load_session(
            adapter=adapter, connection_config={}, base_connection=base_connection
        )

    report: dict[str, Any] = json.loads(
        run_sqlload_project(
            project=project,
            sessions={
                "warehouse": {
                    "adapter": "duckdb",
                    "database": None,
                    "opener": opener,
                    "description": "a DuckDB file",
                    "supports": ["execute_bound"],
                    "options": "{}",
                }
            },
            plan=([], [], False),
        )
    )
    return [table["error"] for table in report["tables"]]


def committed_totals(
    *, project: str, adapter: BaseAdapter, base_connection: Any
) -> tuple[list[int], set[int]]:
    """Load `project`: each committed total `on_rows` heard, in order, and the threads it heard
    them on."""

    totals: list[int] = []
    threads: set[int] = set()

    def on_rows(total: int) -> None:
        totals.append(total)
        threads.add(threading.get_ident())

    def opener() -> LoadSession:
        return open_load_session(
            adapter=adapter, connection_config={}, base_connection=base_connection
        )

    _ = run_sqlload_project(
        project=project,
        sessions={
            "warehouse": {
                "adapter": "duckdb",
                "database": None,
                "opener": opener,
                "description": "a DuckDB file",
                "supports": ["execute_bound"],
                "options": "{}",
            }
        },
        plan=([], [], False),
        callbacks=(on_rows, None),
    )
    return totals, threads


def table_outcomes(
    *, project: str, adapter: BaseAdapter, base_connection: Any
) -> tuple[list[tuple[str, int | None, str | None]], list[tuple[str, int | None, str | None]]]:
    """Load `project`: each outcome `on_table` heard, in order, and each table the run's report
    records, both as (table, rows, error)."""

    heard: list[tuple[str, int | None, str | None]] = []

    def on_table(*, table: str, rows: int | None, error: str | None, required: list[str]) -> None:
        del required
        heard.append((table, rows, error))

    def opener() -> LoadSession:
        return open_load_session(
            adapter=adapter, connection_config={}, base_connection=base_connection
        )

    report: dict[str, Any] = json.loads(
        run_sqlload_project(
            project=project,
            sessions={
                "warehouse": {
                    "adapter": "duckdb",
                    "database": None,
                    "opener": opener,
                    "description": "a DuckDB file",
                    "supports": ["execute_bound"],
                    "options": "{}",
                }
            },
            plan=([], [], False),
            callbacks=(None, on_table),
        )
    )
    return heard, [(table["table"], table["rows"], table["error"]) for table in report["tables"]]


def reserved_while_loading(*, project: str, folder: Path, barrier: threading.Barrier) -> list[int]:
    """Load `project`, whose files connection's `root = "landing"` is under `folder`, into a DuckDB
    file there: the bytes the process's shared budget had reserved at each commit, read once every
    load waiting at `barrier` got there, and before any of them goes on."""

    adapter: BaseAdapter = resolve_adapter(adapter_name="duckdb")
    (folder / "landing" / "orders").mkdir(parents=True)
    (folder / "landing" / "orders" / "1.csv").write_text("id,name\n1,a\n2,b\n")
    connection: Any = adapter.connect({"database": str(folder / "warehouse.duckdb")})
    reserved: list[int] = []

    def on_rows(total: int) -> None:
        del total
        _ = barrier.wait()
        reserved.append((sqlload_memory_budget() or {}).get("reserved", -1))
        _ = barrier.wait()

    _ = run_sqlload_project(
        project=project.replace('root = "landing"', f'root = "{(folder / "landing").as_posix()}"'),
        sessions={
            "warehouse": {
                "adapter": "duckdb",
                "database": None,
                "opener": lambda: open_load_session(
                    adapter=adapter, connection_config={}, base_connection=connection
                ),
                "description": "a DuckDB file",
                "supports": ["execute_bound"],
                "options": "{}",
            }
        },
        plan=([], [], False),
        callbacks=(on_rows, None),
    )
    return reserved


class RecordingSnowflake:
    """A Snowflake adapter that records each statement and sees one existing stage,
    `LAKE_STAGE` on `s3://lake-bucket/`; every other query has no rows."""

    adapter_name: str = "snowflake"

    def __init__(self) -> None:
        self.sent: list[str] = []
        self.lock: threading.Lock = threading.Lock()

    def connect(self, config: dict[str, object]) -> Any:
        return _Autocommit()

    def execute(self, *, connection: Any, sql: str) -> None:
        with self.lock:
            self.sent.append(sql)

    def query(self, *, connection: Any, sql: str, limit: int | None) -> QueryResult:
        self.execute(connection=connection, sql=sql)
        return {True: _LAKE_STAGE_ROWS, False: QueryResult()}[
            "SHOW STAGES LIKE 'LAKE_STAGE'" in sql
        ]

    def close(self, connection: Any) -> None:
        pass


class RecordingDatabricks(RecordingSnowflake):
    """A Databricks adapter that records each statement and the config it connects with."""

    adapter_name: str = "databricks"

    def __init__(self) -> None:
        super().__init__()
        self.connected: list[dict[str, object]] = []

    def connect(self, config: dict[str, object]) -> Any:
        self.connected.append(config)
        return object()


_LAKE_STAGE_ROWS: QueryResult = QueryResult(
    columns=("name", "url", "storage_integration"),
    rows=(("LAKE_STAGE", "s3://lake-bucket/", ""),),
)


# The access key id in an AWS signature's Authorization header.
_ACCESS_KEY: re.Pattern[str] = re.compile(r"Credential=([^/]+)/")


class _Autocommit:
    def autocommit(self, on: bool) -> None:
        pass


@contextmanager
def stub_bucket(bucket: str, files: dict[str, str]) -> Iterator[str]:
    """An S3 endpoint listing and serving `files` (key to text) in `bucket`: its URL."""

    with signing_stub_bucket(bucket, files, []) as endpoint:
        yield endpoint


@contextmanager
def signing_stub_bucket(bucket: str, files: dict[str, str], signers: list[str]) -> Iterator[str]:
    """`stub_bucket`, appending the access key id that signed each request to `signers`."""

    listed: str = "".join(
        f"<Contents><Key>{name}</Key><LastModified>2026-01-03T00:00:00.000Z"
        f'</LastModified><ETag>"{index}"</ETag><Size>{len(text)}</Size></Contents>'
        for index, (name, text) in enumerate(sorted(files.items()))
    )
    replies: dict[str, str] = {f"/{bucket}/{name}": text for name, text in files.items()}
    replies[f"/{bucket}"] = (
        f"<ListBucketResult><Name>{bucket}</Name><IsTruncated>false</IsTruncated>"
        f"{listed}</ListBucketResult>"
    )

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            pass

        def do_GET(self) -> None:
            signers.extend(_ACCESS_KEY.findall(self.headers.get("Authorization", ""))[:1])
            body: bytes = replies[unquote(urlparse(self.path).path)].encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Last-Modified", "Sat, 03 Jan 2026 00:00:00 GMT")
            self.end_headers()
            self.wfile.write(body)

    server: ThreadingHTTPServer = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread: threading.Thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield f"http://127.0.0.1:{server.server_port}"
    finally:
        server.shutdown()
        server.server_close()
