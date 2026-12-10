from __future__ import annotations

import json
import threading
from collections.abc import Iterator
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any
from urllib.parse import parse_qs, unquote, urlparse

from sqlbuild._native import run_sqlload_project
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
            }
        },
        plan=([], [], False),
        on_rows=on_rows,
    )
    return totals, threads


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
        if "RESULT_SCAN" in sql:
            return QueryResult(rows=(("LAKE_STAGE", "s3://lake-bucket/", ""),))
        return QueryResult()

    def close(self, connection: Any) -> None:
        pass


class _Autocommit:
    def autocommit(self, on: bool) -> None:
        pass


@contextmanager
def stub_bucket(files: dict[str, str]) -> Iterator[str]:
    """An S3 endpoint serving `files` (key to text) in any bucket: its URL."""

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            pass

        def do_GET(self) -> None:
            url = urlparse(self.path)
            bucket, _, key = unquote(url.path).lstrip("/").partition("/")
            if not key:
                prefix: str = parse_qs(url.query).get("prefix", [""])[0]
                listed: str = "".join(
                    f"<Contents><Key>{name}</Key><LastModified>2026-01-03T00:00:00.000Z"
                    f'</LastModified><ETag>"{index}"</ETag><Size>{len(text)}</Size></Contents>'
                    for index, (name, text) in enumerate(sorted(files.items()))
                    if name.startswith(prefix)
                )
                self._reply(
                    f"<ListBucketResult><Name>{bucket}</Name><IsTruncated>false</IsTruncated>"
                    f"{listed}</ListBucketResult>"
                )
                return
            self._reply(files[key])

        def _reply(self, text: str) -> None:
            body: bytes = text.encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Last-Modified", "Sat, 03 Jan 2026 00:00:00 GMT")
            self.end_headers()
            self.wfile.write(body)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield f"http://127.0.0.1:{server.server_port}"
    finally:
        server.shutdown()
        server.server_close()
