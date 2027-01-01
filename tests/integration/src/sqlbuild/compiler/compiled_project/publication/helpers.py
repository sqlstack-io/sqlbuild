"""A standalone native API and real SQLite store, with test-only credential provisioning."""

from __future__ import annotations

import ast
import base64
import fcntl
import fnmatch
import gzip
import hashlib
import itertools
import json
import os
import pty
import random
import re
import secrets
import select
import signal
import socket
import sqlite3
import subprocess
import sys
import termios
import threading
import time
import tomllib
from bisect import bisect_right
from collections import Counter, defaultdict
from collections.abc import Callable, Iterator
from contextlib import (
    AbstractContextManager,
    ExitStack,
    closing,
    contextmanager,
    nullcontext,
    suppress,
)
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from functools import partial
from io import StringIO
from itertools import groupby, pairwise
from operator import attrgetter
from pathlib import Path
from typing import Any, Literal, LiteralString, cast
from urllib.error import HTTPError
from urllib.parse import quote
from urllib.request import Request, urlopen
from uuid import uuid4

import duckdb
import psycopg
import pytest
from testcontainers.postgres import PostgresContainer

from scripts.native_tests.constants import POSTGRES_IMAGE
from sqlbuild._native import (
    ColumnMigrationDecision,
    ColumnMigrationEvent,
    Fingerprint,
    MigrationDecision,
    MigrationDiscovery,
    MigrationEvent,
    MigrationRelation,
    OldNameViewEvent,
    OldNameViewEventType,
    StateSqlValueType,
    build_consumption_create_table_sql,
    build_observations_create_table_sql,
    render_state_sql_literal,
    write_fingerprint,
    write_migration_state_event,
)
from sqlbuild.adapter.discovery.main.resolve_adapter import resolve_adapter
from sqlbuild.executor.audit_results.main._write import write_audit_result_records
from sqlbuild.executor.audit_results.models import AuditResultRecord
from sqlbuild.executor.janitor_events.classes.janitor_event_writer import JanitorEventWriter
from sqlbuild.executor.janitor_events.main.create_table_sql import (
    build_janitor_events_create_table_sql,
)
from sqlbuild.executor.janitor_events.models import JanitorEventRecord
from sqlbuild.executor.janitor_events.types import JanitorEventType
from sqlbuild.executor.node_results.classes.direct_store import DirectNodeResultStore
from sqlbuild.executor.node_results.models import NodeResultRecord
from sqlbuild.microbatches.classes.direct_store import DirectMicrobatchEventStore
from sqlbuild.microbatches.classes.event_codec import MicrobatchEventCodec
from sqlbuild.microbatches.constants import MICROBATCH_COLUMNS
from sqlbuild.microbatches.models import MicrobatchEvent, MicrobatchWriteResult
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import (
    PUBLISHABLE_FILES,
    duckshop_orchestration,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    BlockedGroup,
    BlockedProducerLoadTestCase,
    CalendarRefreshTestCase,
    CancelGroup,
    CancelRetryTestCase,
    ClaimedWorker,
    MemberCancelTestCase,
    RestartableControl,
    ScheduledWorker,
    ServedCopy,
    SnapshotApi,
    WorkerDeployment,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.catalog.helpers import (
    record_finished_run,
    request_plan,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.docker.helpers import (
    docker_deployment,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    bearer_headers,
    person_headers,
    person_login,
    person_request,
    provision_person,
    sqlbuild_version,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files
from tests.integration.src.sqlbuild.executor.audit_results.main.helpers import build_record
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files


class RejectedPublicationOutput(StringIO):
    """A caller loses only the result stream, after the real API accepts a publication."""

    def write(self, text: str) -> int:
        raise OSError("synthetic publication result delivery failure")


# A provider whose settings only the project's .env sets; the worker must see them.
REGION_PROVIDER_FILES: dict[str, str] = {
    "python/providers/region.py": (
        "from pydantic import Field, SecretStr\n"
        "from sqlbuild.providers import Provider\n\n\n"
        "class Region(Provider):\n"
        '    """Region settings from the environment."""\n'
        "    token: SecretStr = Field(validation_alias='WORKER_ENV_TOKEN')\n"
        "    code: int = Field(validation_alias='WORKER_ENV_REGION_CODE')\n"
    ),
    "sql/sources/regions.yml": (
        "sources:\n"
        "  - name: raw_regions\n"
        "    description: The region code the provider reads.\n"
        "    managed: true\n"
        "    columns:\n"
        "      - name: code\n"
        "        type: BIGINT\n"
    ),
    "python/nodes/loaders/regions/loader.py": (
        "from python.providers.region import Region\n"
        "from sqlbuild.loaders import loader\n\n\n"
        "@loader(write_strategy='replace')\n"
        "def raw_regions(ctx, region: Region):\n"
        '    """Load the provider\'s region code."""\n'
        "    return [{'code': region.code}]\n"
    ),
}


@contextmanager
def location_process(
    arguments: list[str], log: Path, publications: Path, *, env: dict[str, str] | None = None
) -> Iterator[subprocess.Popen[bytes]]:
    """Own and reap the supervisor even when an assertion interrupts a reload."""
    with log.open("ab") as stderr, publications.open("ab") as stdout:
        process: subprocess.Popen[bytes] = subprocess.Popen(
            arguments, stderr=stderr, stdout=stdout, env=env
        )
        try:
            yield process
        finally:
            process.terminate()
            try:
                _ = process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                _ = process.wait(timeout=5)


def stop_location(
    process: subprocess.Popen[bytes],
    interpreter_pid: int,
    log: Path,
    *,
    expected_exit_code: int = 128 + signal.SIGTERM,
) -> None:
    """Stop `sqb dev` (143) or `sqb location serve` (0) with SIGTERM; its interpreter is reaped."""
    process.send_signal(signal.SIGTERM)
    assert process.wait(timeout=15) == expected_exit_code, log.read_text()
    with pytest.raises(ProcessLookupError):
        os.kill(interpreter_pid, 0)


def open_legacy_warehouse(project: Path, adapter_name: str, connection_key: str) -> tuple[Any, Any]:
    """The caller owns the returned real connection; declarations must never run during reads."""
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                f'name = "orders"\nadapter = "{adapter_name}"\n'
                f'[connections.local]\n{connection_key} = "warehouse.db"\n'
                '[targets.development]\nschema = "main"\n'
            ),
            "orchestration/calendars/unexpected_calendar.py": (
                "from sqlbuild.orchestration import calendar\n"
                'raise AssertionError("unexpected declaration import")\n'
                "@calendar(name='unexpected_calendar', description='Never imported.', "
                "horizon='1d')\n"
                "def unexpected(window):\n    return []\n"
            ),
        },
    )
    adapter: Any = resolve_adapter(adapter_name=adapter_name)
    connection: Any = adapter.connect({connection_key: str(project / "warehouse.db")})
    legacy_sql: str = Path(
        "benchmarks/duckshop/edge_cases/orchestration/legacy_warehouse_state.sql"
    ).read_text()
    for statement in legacy_sql.rstrip().removesuffix(";").split(";"):
        _ = adapter.execute(connection=connection, sql=statement)
    return adapter, connection


def append_legacy_history(
    adapter: Any, connection: Any, rows: list[dict[str, str]], statements: list[str]
) -> None:
    """Append synthetic arrivals with independent observation times to real history tables."""
    for row in rows:
        for statement in statements:
            _ = adapter.execute(connection=connection, sql=statement.format(**row))


def append_audit_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Use the public warehouse writer, including duplicate IDs and an external CLI run."""
    record: AuditResultRecord = replace(
        build_record(),
        run_id="",
        evidence_json=fixture["record"]["evidence_json"],
        evidence_count=1,
        evidence_truncated=True,
        audit_meta_json=fixture["record"]["audit_meta_json"],
    )
    records: list[AuditResultRecord] = [
        replace(record, result_id=f"result-{index:03}") for index in range(fixture["source_rows"])
    ]
    records.extend([records[0]] * fixture["duplicate_rows"])
    records.append(replace(records[0], occurred_at=datetime.fromisoformat(fixture["later_time"])))
    write_audit_result_records(
        connection=connection,
        execute=adapter.execute,
        database=None,
        schema="main",
        records=records,
        render_qualified_name=adapter.render_qualified_name,
        render_framework_type=adapter.render_framework_type,
        render_create_table_sql=adapter.render_create_audit_result_table_sql,
        render_create_index_sqls=adapter.render_create_audit_result_index_sqls,
    )


def append_janitor_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Real chunked archive/delete writes, including repeated write attempts."""
    data: dict[str, Any] = fixture["record"].copy()
    del data["state_database"]
    del data["state_schema"]
    for key in ("occurred_at", "archived_at"):
        data[key] = datetime.fromisoformat(data[key])
    data["event_type"] = JanitorEventType(data["event_type"])
    record: JanitorEventRecord = JanitorEventRecord(**data)
    records: list[JanitorEventRecord] = [
        replace(record, event_id=f"event-{index:03}") for index in range(fixture["source_rows"])
    ]
    records[-1] = replace(
        records[-1],
        event_type=JanitorEventType.DELETE,
        occurred_at=datetime.fromisoformat(fixture["later_time"]),
    )
    _ = adapter.execute(
        connection=connection,
        sql=build_janitor_events_create_table_sql(
            database=None,
            schema="main",
            render_qualified_name=adapter.render_qualified_name,
            render_framework_type=adapter.render_framework_type,
        ),
    )
    writer: JanitorEventWriter = JanitorEventWriter(
        execute=adapter.execute,
        render_qualified_name=adapter.render_qualified_name,
        run_id=record.run_id,
    )
    writer.write(connection=connection, records=tuple(records))
    writer.write(connection=connection, records=(records[0],) * fixture["duplicate_rows"])


def append_microbatch_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Real append-only coordination writer; reading never enters the executor's state path."""
    rows: list[dict[str, Any]] = [
        fixture["record"]
        | {"event_id": f"{fixture['id_prefix']}-{index:03}"}
        | fixture["record_overrides"].get(f"{fixture['id_prefix']}-{index:03}", {})
        for index in range(fixture["source_rows"])
    ]
    records: list[MicrobatchEvent] = []
    for row in rows:
        values: tuple[Any, ...] = tuple(row[column] for column in MICROBATCH_COLUMNS)
        records.append(MicrobatchEventCodec.from_row(values))
    writer: DirectMicrobatchEventStore = DirectMicrobatchEventStore(
        adapter=adapter, connection=connection
    )
    first: MicrobatchWriteResult = writer.write_many(tuple(records))
    assert first.inserted == fixture["source_rows"]
    repeated: MicrobatchWriteResult = writer.write_many((records[0],) * fixture["duplicate_rows"])
    assert repeated.inserted == 0


def append_migration_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Real model-move facts, including idempotent duplicate attempts."""
    data: dict[str, Any] = migration_history_data(fixture, ("origin", "destination"))
    data["discovery"] = MigrationDiscovery(data["discovery"])
    data["decision"] = MigrationDecision(data["decision"])
    record: MigrationEvent = MigrationEvent(**data)
    write_migration_history(
        adapter,
        connection,
        fixture,
        record,
        "model",
        adapter.render_create_migration_state_table_sql(database=None, schema="main"),
        {},
    )


def append_column_migration_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Real column-rename facts, including idempotent duplicate attempts."""
    data: dict[str, Any] = migration_history_data(fixture, ("relation",))
    data["discovery"] = MigrationDiscovery(data["discovery"])
    data["decision"] = ColumnMigrationDecision(data["decision"])
    record: ColumnMigrationEvent = ColumnMigrationEvent(**data)
    write_migration_history(
        adapter,
        connection,
        fixture,
        record,
        "column",
        adapter.render_create_column_migration_state_table_sql(database=None, schema="main"),
        {},
    )


def append_node_result_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Real node-result writer; retried writes repeat rows, which carry no event identity."""
    store: DirectNodeResultStore = DirectNodeResultStore(
        adapter=adapter, connection=connection, database=None, schema="main"
    )
    rows: list[dict[str, Any]] = identified_rows(fixture)
    for row in rows + [rows[0]] * fixture["duplicate_rows"]:
        store.write(
            NodeResultRecord(
                node_type=row["node_type"],
                node_name=row["node_name"],
                target_database=row["target_database"],
                target_schema=row["target_schema"],
                target_name=row["target_name"],
                run_id=row["run_id"],
                status=row["status"],
                payload=json.loads(base64.b64decode(row["payload_json_b64"])),
                metadata=json.loads(base64.b64decode(row["metadata_json_b64"])),
                error_message=row["error_message"],
                materialized=row["materialized"] == "true",
                ts=datetime.fromisoformat(row["ts"]),
            )
        )


def append_consumption_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Consumption rows in the real table layout; retried appends repeat identical rows."""
    _ = adapter.execute(
        connection=connection,
        sql=build_consumption_create_table_sql(
            database=None,
            schema="main",
            render_qualified_name=adapter.render_qualified_name,
            render_framework_type=adapter.render_framework_type,
        ),
    )
    columns: list[str] = list(fixture["record"])[2:]
    types: dict[str, StateSqlValueType] = dict.fromkeys(columns, StateSqlValueType.STRING) | {
        "input_count": StateSqlValueType.INTEGER,
        "recorded_at": StateSqlValueType.TEXT_TIMESTAMP,
    }
    rows: list[dict[str, Any]] = [
        row | {"recorded_at": datetime.fromisoformat(row["recorded_at"])}
        for row in identified_rows(fixture)
    ]
    for row in rows + [rows[0]] * fixture["duplicate_rows"]:
        values: list[str] = [
            render_state_sql_literal(
                value=row[column], declared_type=types[column], timestamp_type="TIMESTAMP"
            )
            for column in columns
        ]
        _ = adapter.execute(
            connection=connection,
            sql=f"INSERT INTO main._sqlbuild_consumption ({', '.join(columns)}) "
            f"VALUES ({', '.join(values)})",
        )


def append_observation_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Observation rows in the real table layout; retried appends repeat identical rows."""
    _ = adapter.execute(
        connection=connection,
        sql=build_observations_create_table_sql(
            database=None,
            schema="main",
            render_qualified_name=adapter.render_qualified_name,
            render_framework_type=adapter.render_framework_type,
        ),
    )
    columns: list[str] = list(fixture["record"])[2:]
    types: dict[str, StateSqlValueType] = dict.fromkeys(columns, StateSqlValueType.STRING) | {
        "observed_at": StateSqlValueType.TEXT_TIMESTAMP
    }
    rows: list[dict[str, Any]] = [
        row | {"observed_at": datetime.fromisoformat(row["observed_at"])}
        for row in identified_rows(fixture)
    ]
    for row in rows + [rows[0]] * fixture["duplicate_rows"]:
        values: list[str] = [
            render_state_sql_literal(
                value=row[column], declared_type=types[column], timestamp_type="TIMESTAMP"
            )
            for column in columns
        ]
        _ = adapter.execute(
            connection=connection,
            sql=f"INSERT INTO main._sqlbuild_observations ({', '.join(columns)}) "
            f"VALUES ({', '.join(values)})",
        )


def identified_rows(fixture: dict[str, Any]) -> list[dict[str, Any]]:
    """The fixture record once per source identity, with its per-identity overrides."""
    return [
        fixture["record"]
        | {fixture["source_key"]: f"{fixture['id_prefix']}-{index:03}"}
        | fixture["record_overrides"].get(f"{fixture['id_prefix']}-{index:03}", {})
        for index in range(fixture["source_rows"])
    ]


def append_old_name_history(adapter: Any, connection: Any, fixture: dict[str, Any]) -> None:
    """Real compatibility-view facts, including nullable and populated expiry."""
    data: dict[str, Any] = migration_history_data(fixture, ("old", "new"))
    data["event_type"] = OldNameViewEventType(data["event_type"])
    data["column_aliases"] = ()
    record: OldNameViewEvent = OldNameViewEvent(**data)
    write_migration_history(
        adapter,
        connection,
        fixture,
        record,
        "old_name",
        adapter.render_create_old_name_view_state_table_sql(database=None, schema="main"),
        {
            "column_aliases": tuple(json.loads(fixture["last_record"]["column_aliases"]).items()),
            "expires_at": datetime.fromisoformat(fixture["last_record"]["expires_at"]),
            "view_sql": fixture["last_record"]["view_sql"],
        },
    )


def migration_history_data(fixture: dict[str, Any], relations: tuple[str, ...]) -> dict[str, Any]:
    """Reconstruct native relation values from the warehouse-shaped fixture."""
    data: dict[str, Any] = fixture["record"].copy()
    del data["state_database"]
    del data["state_schema"]
    data["created_at"] = datetime.fromisoformat(data["created_at"])
    for relation in relations:
        data[relation] = MigrationRelation(
            database=data.pop(f"{relation}_database"),
            schema=data.pop(f"{relation}_schema"),
            name=data.pop(f"{relation}_name"),
        )
    return data


def write_migration_history(
    adapter: Any,
    connection: Any,
    fixture: dict[str, Any],
    record: MigrationEvent | ColumnMigrationEvent | OldNameViewEvent,
    kind: Literal["model", "column", "old_name"],
    create_sql: str,
    last_values: dict[str, Any],
) -> None:
    """Exercise the shared immutable writer with paginated, retried source facts."""
    records: list[Any] = [
        replace(record, event_id=f"{fixture['id_prefix']}-{index:03}")
        for index in range(fixture["source_rows"])
    ]
    records[-1] = replace(
        records[-1], created_at=datetime.fromisoformat(fixture["later_time"]), **last_values
    )
    records.extend([records[0]] * fixture["duplicate_rows"])
    for record in records:
        write_migration_state_event(
            kind=kind,
            connection=connection,
            execute=adapter.execute,
            event=record,
            render_qualified_name=adapter.render_qualified_name,
            create_table_sql=create_sql,
        )


def warehouse_history_page(
    project: Path,
    table: str,
    after: list[str | None] | None = None,
    observed_since: str | None = None,
    **options: int | None,
) -> Any:
    """Exercise the real isolated reader without a server, state database or declaration import."""
    result: subprocess.CompletedProcess[str] = warehouse_history_read(
        project, table, after, observed_since, **options
    )
    assert result.returncode == 0, result.stderr
    return json.loads(result.stdout)


def warehouse_history_read(
    project: Path,
    table: str,
    after: list[str | None] | None = None,
    observed_since: str | None = None,
    **options: int | None,
) -> subprocess.CompletedProcess[str]:
    """One isolated reader exchange, with the reader's own report of a failed read."""
    read: dict[str, Any] = {
        "location": {"database": None, "schema": "main"},
        "after": after,
        "observed_since": observed_since,
    } | options
    return subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "runtime",
            "--server",
            "http://127.0.0.1:1",
            "--location-id",
            "00000000-0000-0000-0000-000000000001",
            "--target",
            "development",
        ],
        input=json.dumps({table: read}) + "\n",
        text=True,
        capture_output=True,
        timeout=20,
        env=os.environ | {"SQLBUILD_CONTROL_DATABASE_URL": "unsupported://must-not-open"},
        check=False,
    )


def warehouse_history_pages(
    project: Path, table: str, observed_since: str | None = None, **options: int | None
) -> list[dict[str, Any]]:
    """Follow bounded source pages, including empty filtered pages with a continuation."""
    pages: list[dict[str, Any]] = []
    after: list[str | None] | None = None
    more: bool = True
    while more:
        page: dict[str, Any] = warehouse_history_page(
            project, table, after, observed_since, **options
        )
        assert "failed" not in page, page
        pages.append(page)
        after = page["next_after"]
        more = after is not None
        assert len(pages) <= 4, "history cursor must advance past duplicate physical rows"
    return pages


def sync_warehouse_history(api: SnapshotApi, batch: dict[str, Any]) -> dict[str, Any]:
    """Deliver one metadata page through the public location transport."""
    request: Request = Request(
        f"{api.url}/api/locations/{api.location_id}/targets/development/metadata",
        data=json.dumps(batch).encode(),
        headers={**bearer_headers(api.bearer), "Content-Type": "application/json"},
    )
    with urlopen(request, timeout=5) as response:
        result: dict[str, Any] = json.load(response)
    return result


def wait_for_generation(
    api: SnapshotApi, target: str, generation: int, process: subprocess.Popen[bytes], log: Path
) -> dict[str, Any]:
    deadline: float = time.monotonic() + 15
    current: dict[str, Any] = {"record": {"generation": 0}}
    while current["record"]["generation"] < generation:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, (
            f"Generation {generation} was not published: {log.read_text()}"
        )
        try:
            current = current_snapshot(api, target)
        except HTTPError as error:
            assert error.code == 404
        time.sleep(0.02)
    assert current["record"]["generation"] == generation, log.read_text()
    return current


def published_generations(publications: Path) -> list[int]:
    """The generation of each complete line the location has printed to `publications`."""
    printed: str = publications.read_text()
    return [
        json.loads(line)["generation"] for line in printed[: printed.rfind("\n") + 1].splitlines()
    ]


def wait_for_published_lines(
    publications: Path, generations: list[int], process: subprocess.Popen[bytes], log: Path
) -> None:
    """Wait until the location has printed a line for each of `generations`, which it writes only
    after the server already shows the generation."""
    deadline: float = time.monotonic() + 15
    while published_generations(publications) != generations:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, publications.read_text() + log.read_text()
        time.sleep(0.02)


def wait_for_log(
    process: subprocess.Popen[bytes], log: Path, text: str, *, timeout: float = 15
) -> None:
    deadline: float = time.monotonic() + timeout
    while text not in log.read_text():
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()
        time.sleep(0.02)


def wait_for_log_count(
    process: subprocess.Popen[bytes], log: Path, text: str, count: int, *, timeout: float = 45
) -> str:
    """Wait until `text` has been logged `count` times; returns the log."""
    deadline: float = time.monotonic() + timeout
    while (logged := log.read_text()).count(text) < count:
        assert process.poll() is None, logged
        assert time.monotonic() < deadline, logged
        time.sleep(0.05)
    return logged


def launcher_health(health_url: str) -> dict[str, Any]:
    """The sandbox worker's component in a server's health report."""
    try:
        with urlopen(health_url, timeout=5) as response:
            report: dict[str, Any] = json.load(response)
    except HTTPError as degraded:
        # A report with a component that isn't healthy is served as 503.
        assert degraded.code == 503
        report = json.load(degraded)
    names: list[str] = [component["component"] for component in report["components"]]
    assert names.count("sandbox_worker") == 1, report
    return {component["component"]: component for component in report["components"]}[
        "sandbox_worker"
    ]


def wait_for_launcher_health(
    process: subprocess.Popen[bytes], log: Path, status: str, *, timeout: float = 45
) -> dict[str, Any]:
    """Wait until the running `sqb server` reports its worker launcher as `status`, while the
    server keeps running; returns that component."""
    health_url: str = api_address(process, log) + "/api/health"
    deadline: float = time.monotonic() + timeout
    while (launcher := launcher_health(health_url))["status"] != status:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, (launcher, log.read_text())
        time.sleep(0.1)
    assert process.poll() is None, log.read_text()
    return launcher


def wait_for_development_ready(
    process: subprocess.Popen[bytes], log: Path, *, timeout: float = 60
) -> tuple[str, str]:
    """The UI URL and location ID from `sqb dev`'s plain `ready` block."""
    wait_for_log(process, log, "  location   ", timeout=timeout)
    text: str = log.read_text()
    url: str = text.partition("\u2713 ready  ")[2].splitlines()[0]
    identity: str = text.partition("  location   ")[2].split()[0]
    return url, identity


def wait_for_connection_health(
    api: SnapshotApi, process: subprocess.Popen[bytes], log: Path
) -> dict[str, Any]:
    """The location's first connection report, sent once its own connection check finished."""
    deadline: float = time.monotonic() + 45
    reports: list[dict[str, Any]] = []
    while not reports:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()
        time.sleep(0.05)
        reports = list(
            filter(
                lambda health: health["kind"] == "connection",
                (report["report"]["health"] for report in location_health_reports(api)),
            )
        )
    return reports[0]


def read_terminal_until(
    terminal: int,
    process: subprocess.Popen[bytes],
    done: Callable[[str], bool],
    *,
    timeout: float = 60,
) -> str:
    """Everything the process wrote to its terminal until `done` holds, read as it arrives."""
    deadline: float = time.monotonic() + timeout
    written: bytes = b""
    while not done(written.decode(errors="replace")):
        assert process.poll() is None, written.decode(errors="replace")
        assert time.monotonic() < deadline, written.decode(errors="replace")
        readable, _, _ = select.select([terminal], [], [], 0.1)
        written += b"".join(os.read(ready, 65536) for ready in readable)
    return written.decode(errors="replace")


def wait_for_idle_sync(process: subprocess.Popen[bytes], log: Path) -> None:
    """Wait until the latest synchronization has completed, so a held lock meets the next one."""

    deadline: float = time.monotonic() + 45
    text: str = log.read_text()
    while text.rfind("synchronization completed") < text.rfind("Reading warehouse history"):
        assert process.poll() is None, text
        assert time.monotonic() < deadline, text
        time.sleep(0.05)
        text = log.read_text()


def check_in(api: SnapshotApi, target: str) -> None:
    """Report a heartbeat for `target`, as a running location does, so it accepts work."""
    report: dict[str, Any] = {
        "event_id": str(uuid4()),
        "session_id": str(uuid4()),
        "target": target,
        "health": {"kind": "heartbeat"},
    }
    request: Request = Request(
        f"{api.url}/api/locations/{api.location_id}/health",
        data=json.dumps(report).encode(),
        headers={**bearer_headers(api.bearer), "Content-Type": "application/json"},
        method="POST",
    )
    with urlopen(request, timeout=5) as response:
        assert json.load(response) == {"applied": True}


def location_health_reports(api: SnapshotApi) -> list[dict[str, Any]]:
    request: Request = Request(
        f"{api.url}/api/locations/{api.location_id}/health",
        headers={**bearer_headers(api.bearer)},
    )
    with urlopen(request, timeout=2) as response:
        return json.load(response)


def wait_for_warehouse_sync_health(
    api: SnapshotApi,
    expected: dict[str, Any],
    process: subprocess.Popen[bytes],
    log: Path,
    *,
    after: datetime,
) -> list[dict[str, Any]]:
    deadline: float = time.monotonic() + 45
    reports: list[dict[str, Any]] = []
    while {report["report"]["health"]["table"] for report in reports} != set(expected["tables"]):
        assert process.poll() is None, log.read_text()
        by_outcome: dict[tuple[str, str | None, bool], list[dict[str, Any]]] = {}
        for report in location_health_reports(api):
            health: dict[str, Any] = report["report"]["health"]
            key: tuple[str, str | None, bool] = (
                health["kind"],
                health.get("failure"),
                datetime.fromisoformat(report["received_at"]) > after,
            )
            by_outcome.setdefault(key, []).append(report)
        reports = list(
            filter(
                lambda report: report["report"]["health"]["table"] in expected["tables"],
                by_outcome.get(("warehouse_sync", expected["failure"], True), []),
            )
        )
        assert time.monotonic() < deadline, (reports, log.read_text())
        time.sleep(0.05)
    for report in reports:
        assert report["report"]["target"] == "development"
        health = report["report"]["health"]
        assert health["generation"] == 1
        assert health["location"] == {"database": None, "schema": "main"}
        assert 0 <= health["records_sent"] <= 2000
        assert health["elapsed_millis"] > 0
        assert bool(health.get("error")) == (expected["failure"] == "read"), health
    return reports


def wait_for_table_sync(
    api: SnapshotApi,
    table: str,
    process: subprocess.Popen[bytes],
    log: Path,
    *,
    after: datetime,
) -> None:
    """Wait for a report that `table` synced cleanly in a sync cycle begun after `after`."""
    deadline: float = time.monotonic() + 45
    while not any(
        _synced_without_failure(report, table, after) for report in location_health_reports(api)
    ):
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()
        time.sleep(0.1)


def _synced_without_failure(report: dict[str, Any], table: str, after: datetime) -> bool:
    health: dict[str, Any] = report["report"]["health"]
    return (health["kind"], health.get("table"), health.get("failure")) == (
        "warehouse_sync",
        table,
        None,
    ) and datetime.fromisoformat(report["received_at"]) - timedelta(
        milliseconds=health["progress"]["elapsed_millis"]
    ) > after


def wait_for_location_health(
    api: SnapshotApi,
    target: str,
    health: dict[str, Any],
    process: subprocess.Popen[bytes],
    log: Path,
    *,
    minimum_reports: int = 1,
) -> dict[str, Any]:
    """Wait for reports matching every field of `health`; fields it leaves out may differ."""
    deadline: float = time.monotonic() + 15 + 30 * (minimum_reports - 1)
    key: tuple[str, str] = (target, json.dumps(health, sort_keys=True))
    observations: dict[tuple[str, str], dict[str, dict[str, Any]]] = {}
    while len(observations.get(key, ())) < minimum_reports:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()
        for report in reversed(location_health_reports(api)):
            event_id: str = report["report"]["event_id"]
            reported: dict[str, Any] = report["report"]["health"]
            observed_key: tuple[str, str] = (
                report["report"]["target"],
                json.dumps({name: reported.get(name) for name in health}, sort_keys=True),
            )
            observations.setdefault(observed_key, {})[event_id] = report
        time.sleep(0.02)
    return list(observations[key].values())[-1]


def published_connection_health(
    api: SnapshotApi,
    expected: tuple[str, bool],
    published: tuple[dict[str, Any], str],
    process: subprocess.Popen[bytes],
    log: Path,
) -> dict[str, Any]:
    """The timed connection check after a snapshot published, on a local DuckDB connection."""
    target, healthy = expected
    snapshot, trigger = published
    health: dict[str, Any] = wait_for_location_health(
        api,
        target,
        {
            "kind": "connection",
            "generation": snapshot["record"]["generation"],
            "healthy": healthy,
            "trigger": trigger,
        },
        process,
        log,
    )
    assert isinstance(health["report"]["health"]["elapsed_millis"], int)
    connection: dict[str, Any] = snapshot["documents"]["connection"]
    assert (connection["adapter"], connection["auth_method"]) == ("duckdb", "none")
    return health


def wait_for_interpreter(process: subprocess.Popen[bytes], pidfile: Path, log: Path) -> int:
    deadline: float = time.monotonic() + 15
    while not pidfile.exists():
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()
        time.sleep(0.02)
    return int(pidfile.read_text())


def wait_for_location_work(
    api: SnapshotApi, request_id: str, process: subprocess.Popen[bytes], log: Path
) -> dict[str, Any]:
    """Observe completion through the scoped API rather than private coordination tables."""
    request: Request = Request(
        f"{api.url}/api/locations/{api.location_id}/work/{request_id}",
        headers={**bearer_headers(api.bearer)},
    )
    deadline: float = time.monotonic() + 15
    result: dict[str, Any] = {"result_json": None}
    while result["result_json"] is None:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()
        with urlopen(request, timeout=2) as response:
            result = json.load(response)
        time.sleep(0.02)
    return result


def plan_document(
    worker: ScheduledWorker, session: tuple[str, str], command: list[str], *, live: bool = False
) -> dict[str, Any]:
    """The document of a person's plan of `command`, read `live` from the warehouse if asked."""
    request_id: str = str(uuid4())
    _ = person_request(
        worker.api,
        f"/api/control/locations/{worker.api.location_id}/targets/development/plans",
        body={"request_id": request_id, "command": command, "fresh": True, "live": live},
        session=session,
    )
    work: dict[str, Any] = wait_for_location_work(
        worker.api, request_id, worker.process, worker.log.parent / "location.log"
    )
    return work["result_json"]["outcome"]["document"]


def plan_nodes(
    worker: ScheduledWorker, session: tuple[str, str], command: list[str]
) -> dict[str, str]:
    """Each node a person's plan of `command` names, with what it would do to it.

    Plans once the copy it reads holds what the published job's run wrote.
    """
    wait_for_copy_of_first_run(worker)
    document: dict[str, Any] = plan_document(worker, session, command)
    return {node["node"]: node["action"] for node in document["nodes"]}


def wait_for_copy_of_first_run(worker: ScheduledWorker) -> None:
    """Wait until the catalog and the state tables the published job wrote synced after its run."""
    built: dict[str, Any] = wait_for_run(
        worker.api, worker.process, worker.log, job_key="annual_orders_job"
    )
    for table in ("catalog", "consumption", "fingerprints"):
        wait_for_table_sync(
            worker.api,
            table,
            worker.process,
            worker.log.parent / "location.log",
            after=datetime.fromisoformat(built["ended_at"]),
        )


def signed_in_admin(worker: ScheduledWorker) -> tuple[str, str]:
    """An admin's session, once the job the location published has run."""
    _ = wait_for_run(worker.api, worker.process, worker.log, job_key="annual_orders_job")
    admin: dict[str, Any] = provision_person(
        worker.log.parent / "control", "create-user", "orders-admin"
    )
    return person_login(worker.api, admin["name"])


def network_address() -> str:
    """The IPv4 address other hosts reach this machine on; connecting UDP sends nothing."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as route:
        route.connect(("192.0.2.1", 9))
        address: str = route.getsockname()[0]
    return address


# As long as the other launch waits here. A warm server is ready in under a second, but on a
# slow hosted runner the first starts of a session have taken over 10 s.
SERVER_READY_TIMEOUT_SECONDS: float = 45.0
# A run reports finished before the location's process lets go of the DuckDB warehouse file.
WAREHOUSE_RELEASE_TIMEOUT_SECONDS: float = 45.0


def api_address(process: subprocess.Popen[bytes], log: Path) -> str:
    """Wait for bounded native startup, never publishing an unready address."""
    deadline: float = time.monotonic() + SERVER_READY_TIMEOUT_SECONDS
    while "Control API ready: " not in log.read_text():
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, f"Native API did not become ready:\n{log.read_text()}"
        time.sleep(0.02)
    return "http://" + log.read_text().partition("Control API ready: ")[2].splitlines()[0]


def control_query(
    database: str, statement: LiteralString, *parameters: object
) -> list[tuple[Any, ...]]:
    """One committed statement's rows, with `?` placeholders, from either kind of control store."""

    def on_sqlite() -> list[tuple[Any, ...]]:
        with closing(sqlite3.connect(database.removeprefix("sqlite://"))) as control, control:
            return control.execute(statement, parameters).fetchall()

    def on_postgres() -> list[tuple[Any, ...]]:
        with psycopg.connect(database) as control:
            return control.execute(statement.replace("?", "%s"), parameters).fetchall()

    return {True: on_sqlite, False: on_postgres}[database.startswith("sqlite://")]()


def recalled_skip_causes(database: str, resource_name: str) -> list[tuple[object, object]]:
    """Each recalled skip of `resource_name`, as (the upstream it read, where its skip started)."""

    rows: list[tuple[Any, ...]] = control_query(
        database,
        "SELECT CAST(payload AS TEXT) FROM recall_events "
        "WHERE event_type='resource_attempt_skipped' AND resource_name=?",
        resource_name,
    )
    payloads: list[dict[str, object]] = [json.loads(payload) for (payload,) in rows]
    return [(payload.get("because_of"), payload.get("root")) for payload in payloads]


@contextmanager
def postgres_database() -> Iterator[str]:
    """A throwaway PostgreSQL control store."""
    with PostgresContainer(POSTGRES_IMAGE, driver=None) as postgres:
        yield postgres.get_connection_url()


def control_database(backend: str) -> AbstractContextManager[str | None]:
    """The store's URL, or None for the SQLite one each server creates."""
    databases: dict[str, Callable[[], AbstractContextManager[str | None]]] = {
        "sqlite": partial(nullcontext, None),
        "postgres": postgres_database,
    }
    return databases[backend]()


# A request line's path, without its query.
_REQUEST_PATH: re.Pattern[bytes] = re.compile(
    rb"(?:GET|POST|PUT|DELETE) (/[^ ?]*)[^ ]* HTTP/1\.1\r\n"
)
# A worker's request line: the part of its run's API path after the run ID.
_RUN_REQUEST: re.Pattern[bytes] = re.compile(
    rb"(?:GET|POST) /api/runs/[0-9a-f-]+/([a-z/]+) HTTP/1\.1\r\n"
)


class ControlRelay:
    """A TCP relay in front of a control server that counts each worker request by its path after
    the run ID, and goes down as a stopped server does: refusing connections and dropping open
    ones."""

    def __init__(self, upstream: str) -> None:
        address: list[str] = upstream.removeprefix("http://").split(":")
        self.upstream: tuple[str, int] = (address[0], int(address[1]))
        self.requests: Counter[str] = Counter()
        # Every request's path, and the statuses to answer a path's next requests with.
        self.paths: Counter[str] = Counter()
        self.answers: defaultdict[str, list[int]] = defaultdict(list)
        # Path patterns from whose first matching request on the relay holds every answer.
        self.stalls: list[str] = []
        self._answers_flow: threading.Event = threading.Event()
        self._answers_flow.set()
        self.calendar_edits: list[Path] = []
        # When the test last took the relay down.
        self.down_since: datetime = datetime.now(UTC)
        self._lock: threading.Lock = threading.Lock()
        self._connections: set[socket.socket] = set()
        self._listener: socket.socket = socket.create_server(("127.0.0.1", 0))
        self.port: int = self._listener.getsockname()[1]
        self._serve(self._listener)

    @property
    def url(self) -> str:
        return f"http://127.0.0.1:{self.port}"

    @property
    def server_url(self) -> str:
        """The control server itself, which a test reads while the relay is down."""
        return f"http://{self.upstream[0]}:{self.upstream[1]}"

    def answer(self, path: str, status: int) -> None:
        """Answer the next request for `path` with `status` instead of relaying it."""
        with self._lock:
            self.answers[path].append(status)

    def stall(self, pattern: str) -> None:
        """From the first request whose path matches `pattern`, relay requests but hold every answer
        until `resume`, as a server that committed a request and then stopped answering."""
        with self._lock:
            self.stalls.append(pattern)

    def resume(self) -> None:
        with self._lock:
            self.stalls.clear()
        self._answers_flow.set()

    def down(self) -> None:
        with self._lock:
            connections, self._connections = self._connections, set()
        # Closing alone leaves a thread blocked in accept() serving new connections.
        for stopped in [self._listener, *connections]:
            with suppress(OSError):
                stopped.shutdown(socket.SHUT_RDWR)
            stopped.close()

    def up(self) -> None:
        self._listener = socket.create_server(("127.0.0.1", self.port))
        self._serve(self._listener)

    def _serve(self, listener: socket.socket) -> None:
        threading.Thread(target=self._accept, args=(listener,), daemon=True).start()

    def _accept(self, listener: socket.socket) -> None:
        while True:
            try:
                client, _ = listener.accept()
                server: socket.socket = socket.create_connection(self.upstream)
            except OSError:
                return
            with self._lock:
                self._connections |= {client, server}
            for pump, source, target in (
                (self._count, client, server),
                (self._pump, server, client),
            ):
                threading.Thread(target=pump, args=(source, target), daemon=True).start()

    def _count(self, source: socket.socket, target: socket.socket) -> None:
        """Relay a worker's requests, counting each one's path."""
        pending: bytes = b""
        reply: bytes = b""
        try:
            while (data := source.recv(65536)) and not (reply := self._reply(data)):
                pending += data
                end: int = 0
                for request in _RUN_REQUEST.finditer(pending):
                    with self._lock:
                        self.requests[request.group(1).decode()] += 1
                    end = request.end()
                pending = pending[end:][-512:]
                target.sendall(data)
            source.sendall(reply)
        except OSError:
            pass
        finally:
            source.close()
            target.close()

    def _reply(self, data: bytes) -> bytes:
        """Count each request in `data` by its path, and the answer to send instead of relaying
        it, which is empty unless a test set one for one of those paths."""
        statuses: list[int] = []
        with self._lock:
            for request in _REQUEST_PATH.finditer(data):
                path: str = request.group(1).decode()
                self.paths[path] += 1
                for pattern in self.stalls:
                    for _ in fnmatch.filter([path], pattern):
                        self._answers_flow.clear()
                statuses += self.answers[path][:1]
                del self.answers[path][:1]
        return b"".join(
            f"HTTP/1.1 {status} Relay\r\ncontent-type: application/json\r\n"
            "content-length: 2\r\nconnection: close\r\n\r\n{}".encode()
            for status in statuses[-1:]
        )

    def _pump(self, source: socket.socket, target: socket.socket) -> None:
        """Relay the server's answers."""
        pending: bytes = b""
        try:
            while data := source.recv(65536):
                pending += data
                for _ in re.finditer(b'"callback":', pending):
                    for provider in self.calendar_edits:
                        provider.write_text(
                            provider.read_text().replace("seconds=offset", "seconds=offset+1")
                        )
                    self.calendar_edits.clear()
                pending = pending[-10:]
                self._answers_flow.wait()
                target.sendall(data)
        except OSError:
            pass
        finally:
            source.close()
            target.close()


@contextmanager
def relayed_control(monkeypatch: pytest.MonkeyPatch) -> Iterator[list[ControlRelay]]:
    """Reach the control server, from the location and its workers, through a `ControlRelay`."""
    relays: list[ControlRelay] = []
    original: Callable[..., AbstractContextManager[SnapshotApi]] = snapshot_api

    @contextmanager
    def relayed(directory: Path, **options: Any) -> Iterator[SnapshotApi]:
        with original(directory, **options) as api:
            relay: ControlRelay = ControlRelay(api.url)
            relays.append(relay)
            try:
                yield api._replace(url=relay.url)
            finally:
                relay.down()

    monkeypatch.setattr(sys.modules[__name__], "snapshot_api", relayed)
    yield relays


# Held items wait for `release` in their directory, then each prints one line.
_HELD_ITEMS: str = '''\
import time
from pathlib import Path

from sqlbuild.assets import AssetContext, asset
from sqlbuild.discovery import Discovered, Item, discover
from sqlbuild.refs import model

DIRECTORY = Path({directory!r})


@discover
def fulfilment_plan() -> Discovered:
    """The orders to fulfil."""
    return Discovered(items=[Item(id=f"{{n:03d}}") for n in range({items})], max_parallel=16)


@asset(for_each=fulfilment_plan, depends_on=model("orders"))
def fulfil(ctx: AssetContext) -> None:
    """Wait for the release, then print one line."""
    (DIRECTORY / f"{{ctx.discovered.item}}.started").touch()
    while not (DIRECTORY / "release").exists():
        time.sleep(0.02)
    print(f"fulfilled {{ctx.discovered.item}}")
    (DIRECTORY / f"{{ctx.discovered.item}}.done").touch()
'''


def held_items_execution(description: str, directory: Path, items: int) -> WorkerExecutionTestCase:
    """A job that builds `orders`, then `items` asset items held until `release` exists."""
    return WorkerExecutionTestCase(
        description=description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="",
        expected_status="success",
        expected_rows=[],
        files=node_module_files(
            "python/nodes/fulfil.py", _HELD_ITEMS.format(directory=str(directory), items=items)
        ),
        default_job_files={
            "orchestration/jobs/annual_orders_job.toml": (
                'name = "annual_orders_job"\n'
                'description = "Fulfil the orders."\n'
                'select = "orders fulfil"\n'
                # Items in the build take its slots: enough for the 16 the outage waits on at once.
                "[settings]\nconcurrency = 16\n"
            )
        },
    )


def outage_during_the_build(
    place: tuple[Path, int], relay: ControlRelay, worker: ScheduledWorker
) -> int:
    """Take the server down once the first items have started, then let every item finish while
    it is down: how many items had started before it went down."""
    directory, items = place
    deadline: float = time.monotonic() + 60
    while len(list(directory.glob("*.started"))) < min(items, 16):
        assert worker.process.poll() is None, worker.log.read_text()
        assert time.monotonic() < deadline, worker.log.read_text()
        time.sleep(0.05)
    started: int = len(list(directory.glob("*.started")))
    relay.down()
    relay.down_since = datetime.now(UTC)
    (directory / "release").touch()
    while len(list(directory.glob("*.done"))) < items:
        assert time.monotonic() < deadline, worker.log.read_text()
        time.sleep(0.05)
    return started


@contextmanager
def snapshot_api(
    directory: Path, *, server_arguments: tuple[str, ...] = (), database_url: str | None = None
) -> Iterator[SnapshotApi]:
    """Only this fixture seeds the control database; the code location uses HTTP exclusively."""
    directory.mkdir(parents=True)
    environment: dict[str, str] = _server_environment(directory, database_url)
    database: str = database_url or f"sqlite://{directory}/.sqlbuild/control.sqlite3"
    process, url = _start_server(
        (directory, "server.log"), environment, ("--port", "0", *server_arguments)
    )
    try:
        yield _seed_location(database, url)
    finally:
        _stop_server(process)


@contextmanager
def restartable_control(
    directory: Path, *, server_arguments: tuple[str, ...] = ()
) -> Iterator[RestartableControl]:
    """`snapshot_api` on a fixed port; `restart` stops the server, runs `while_down`, and starts
    it again on the same address."""
    directory.mkdir(parents=True)
    environment: dict[str, str] = _server_environment(directory, None)
    database: str = f"sqlite://{directory}/.sqlbuild/control.sqlite3"
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port: int = probe.getsockname()[1]
    arguments: tuple[str, ...] = ("--port", str(port), *server_arguments)
    first, url = _start_server((directory, "server.log"), environment, arguments)
    servers: list[subprocess.Popen[bytes]] = [first]

    def restart(while_down: Callable[[], object]) -> None:
        _stop_server(servers[-1])
        _ = while_down()
        log: str = f"server-{len(servers)}.log"
        servers.append(_start_server((directory, log), environment, arguments)[0])

    try:
        yield RestartableControl(_seed_location(database, url), database, restart)
    finally:
        _stop_server(servers[-1])


def work_check_ins(database: str, location_id: str) -> list[tuple[Any, ...]]:
    """Each process of the location the server knows, with when it last checked in."""
    return control_query(
        database,
        "SELECT instance_id, last_seen_at FROM sqb_location_instances WHERE location_id=?",
        location_id,
    )


def work_refusals(logged: str) -> list[str]:
    """The location's logged work requests the server refused."""
    return re.findall(
        r"^Location work request failed: API refused the request with HTTP 400.*$",
        logged,
        re.MULTILINE,
    )


def wait_for_work_recovery(
    process: subprocess.Popen[bytes],
    check_in: tuple[str, str, list[tuple[Any, ...]]],
    location_log: tuple[Path, int],
) -> str:
    """Wait until the location checked in again since `before` and logged no refused work request
    after its last recovery; returns its log since `mark`."""
    database, location_id, before = check_in
    log, mark = location_log
    deadline: float = time.monotonic() + 45
    while not (
        before != (now := work_check_ins(database, location_id))
        and now
        and (logged := log.read_text()[mark:]).rfind("Location work requests accepted again after")
        >= logged.rfind("Location work request failed: API refused the request with HTTP 400")
    ):
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()[mark:]
        time.sleep(0.1)
    return log.read_text()[mark:]


def _server_environment(directory: Path, database_url: str | None) -> dict[str, str]:
    environment: dict[str, str] = os.environ.copy()
    environment.pop("SQLBUILD_CONTROL_DATABASE_URL", None)
    environment.pop("SQLBUILD_PLATFORM_WEBHOOK_URL", None)
    environment.pop("SQLBUILD_SECURITY_AUDIT_WEBHOOK_URL", None)
    environment["XDG_STATE_HOME"] = str(directory / "state")
    return (
        environment
        | {
            True: {},
            False: {"SQLBUILD_CONTROL_DATABASE_URL": str(database_url)},
        }[database_url is None]
    )


def _start_server(
    log_file: tuple[Path, str], environment: dict[str, str], arguments: tuple[str, ...]
) -> tuple[subprocess.Popen[bytes], str]:
    """A ready server run in `log_file`'s directory, logging to that file."""
    directory, name = log_file
    log: Path = directory / name
    with log.open("wb") as stderr:
        process: subprocess.Popen[bytes] = subprocess.Popen(
            [str(Path(sys.executable).with_name("sqb")), "server", "--no-scheduler", *arguments],
            cwd=directory,
            env=environment,
            stdout=subprocess.DEVNULL,
            stderr=stderr,
        )
    try:
        return process, api_address(process, log)
    except BaseException:
        _stop_server(process)
        raise


def _stop_server(process: subprocess.Popen[bytes]) -> None:
    process.terminate()
    try:
        _ = process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        _ = process.wait(timeout=5)


def _seed_location(database: str, url: str) -> SnapshotApi:
    location_id: str = str(uuid4())
    token_id: str = str(uuid4())
    bearer: str = f"{token_id}.{secrets.token_hex(32)}"
    now: datetime = datetime.now(UTC)
    _ = control_query(
        database,
        "INSERT INTO sqb_locations (location_id,name,created_by,created_at) "
        "VALUES (?, 'orders', 'test-admin', ?) RETURNING location_id",
        location_id,
        now.isoformat(),
    )
    _ = control_query(
        database,
        "INSERT INTO sqb_access_tokens "
        "(token_id,secret_hash,location_id,scope_json,created_at,expires_at) "
        "VALUES (?,?,?,?,?,?) RETURNING token_id",
        token_id,
        hashlib.sha256(bearer.encode()).hexdigest(),
        location_id,
        json.dumps({"kind": "location", "location_id": location_id}),
        now.isoformat(),
        (now + timedelta(hours=1)).isoformat(),
    )
    return SnapshotApi(url=url, location_id=location_id, bearer=bearer)


def current_snapshot(api: SnapshotApi, target: str) -> dict[str, Any]:
    """Observe the public API instead of inspecting stored snapshot implementation details."""
    request: Request = Request(
        f"{api.url}/api/locations/{api.location_id}/targets/{quote(target, safe='')}/snapshots",
        headers={**bearer_headers(api.bearer)},
    )
    with urlopen(request, timeout=5) as response:
        result: dict[str, Any] = json.load(response)
    return result


def toml_table(value: dict[str, Any]) -> str:
    """Inline TOML table; every key is quoted so any name survives."""
    return (
        "{"
        + ", ".join(f"{json.dumps(str(key))} = {toml_value(item)}" for key, item in value.items())
        + "}"
    )


def toml_array(value: list[Any]) -> str:
    """Inline TOML array."""
    return "[" + ", ".join(toml_value(item) for item in value) + "]"


def toml_value(value: Any) -> str:
    """One-line TOML for JSON-shaped settings; scalars share JSON's spelling."""
    writers: dict[type, Callable[[Any], str]] = {dict: toml_table, list: toml_array}
    return writers.get(type(value), json.dumps)(value)


def write_server_config(path: Path, sections: dict[str, Any]) -> None:
    """Write `server.toml` with each section as an inline table."""
    _ = path.write_text(
        "".join(f"{name} = {toml_value(value)}\n" for name, value in sections.items())
    )


def native_launcher(directory: Path, executable: str) -> AbstractContextManager[WorkerDeployment]:
    """Use the installed native launcher without a synthetic child."""
    return nullcontext(
        WorkerDeployment(
            "local", {"project_dir": str(directory / "project"), "executable": executable}
        )
    )


@contextmanager
def uncooperative_launcher(directory: Path, executable: str) -> Iterator[WorkerDeployment]:
    """Own a synthetic process that ignores TERM, including cleanup after a failed assertion."""
    del executable
    script: Path = directory / "worker"
    _ = script.write_text(
        f"#!{sys.executable}\nimport os, signal, sys, time\nfrom pathlib import Path\n"
        f"if sys.argv[1:] == ['--version']:\n    sys.exit(print('sqb {sqlbuild_version()}'))\n"
        "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
        "Path('worker.pid').write_text(str(os.getpid()))\n"
        "time.sleep(90)\n"
    )
    script.chmod(0o700)
    try:
        yield WorkerDeployment(
            "local", {"project_dir": str(directory / "project"), "executable": str(script)}
        )
    finally:
        with suppress(FileNotFoundError, ProcessLookupError):
            os.kill(int((directory / "project/worker.pid").read_text()), signal.SIGKILL)


@contextmanager
def scheduled_worker(
    directory: Path,
    monkeypatch: pytest.MonkeyPatch,
    test_case: WorkerExecutionTestCase,
    *,
    server_arguments: tuple[str, ...] = (),
    serve_sensors: bool = True,
    serve_location: bool = False,
    scheduler_settings: dict[str, Any] | None = None,
    database_url: str | None = None,
    embedded_server: bool = False,
) -> Iterator[ScheduledWorker]:
    """Declare, publish and queue isolated DuckDB work without provisioning claims; with
    `embedded_server`, a `sqb server` runs the scheduler and serves its health, as deployments
    do. A project with sensors, or `serve_location`, also gets a serving location."""
    project: Path = directory / "project"
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                '[targets.development]\nschema = "main"\n'
                "[pools]\n"
                + "".join(f"{name} = {limit}\n" for name, limit in test_case.pools.items())
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.', materialized table);\n" + test_case.model_sql + "\n"
            ),
            "python/nodes/environment_guard.py": (
                "import os\n"
                "if 'SQLBUILD_RUN_TOKEN' in os.environ:\n"
                "    assert 'SQLBUILD_PLATFORM_WEBHOOK_URL' not in os.environ\n"
                "    assert 'SQLBUILD_SECURITY_AUDIT_WEBHOOK_URL' not in os.environ\n"
            ),
        }
        | test_case.default_job_files
        | test_case.files,
    )
    test_case.warehouse_setup(project / "warehouse.duckdb")
    executable: str = str(Path(sys.executable).with_name("sqb"))
    launchers: dict[str, Callable[[Path, str], AbstractContextManager[WorkerDeployment]]] = {
        "native": native_launcher,
        "docker": docker_deployment,
        "uncooperative": uncooperative_launcher,
    }
    with (
        snapshot_api(
            directory / "control", server_arguments=server_arguments, database_url=database_url
        ) as api,
        launchers[test_case.launcher](directory, executable) as deployment,
    ):
        published: subprocess.CompletedProcess[str] = subprocess.run(
            [
                executable,
                "location",
                "publish",
                "--project-dir",
                str(project),
                "--location-id",
                api.location_id,
                "--target",
                "development",
                "--server",
                api.url,
                "--generation",
                "1",
                *deployment.publication_arguments,
            ],
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
        assert published.returncode == 0, published.stderr
        write_files(project_dir=project, files=test_case.files_after_publication)
        configuration: Path = directory / "server.toml"
        launcher: dict[str, Any] = (
            {
                "location": "orders",
                "target": "development",
                "server_url": api.url,
                "slots": 1,
            }
            | deployment.configuration
            | test_case.launcher_settings
        )
        write_server_config(
            configuration,
            {"sandbox_workers": {deployment.kind: [launcher]}} | (scheduler_settings or {}),
        )
        control_store: Path = directory / "control/.sqlbuild/control.sqlite3"

        def edit_sqlite_store() -> None:
            with sqlite3.connect(control_store) as control:
                _ = control.executescript(test_case.store_setup)
                test_case.store_edit(control)

        # A case's store edits are SQLite's.
        {True: edit_sqlite_store, False: lambda: None}[database_url is None]()
        monkeypatch.setenv(
            "SQLBUILD_SCHEDULER_TEST_STORE", database_url or f"sqlite://{control_store}"
        )
        monkeypatch.setenv(
            "SQLBUILD_PLATFORM_WEBHOOK_URL",
            "http://127.0.0.1:1/events?token=synthetic-delivery-credential",
        )
        monkeypatch.setenv(
            "SQLBUILD_SECURITY_AUDIT_WEBHOOK_URL",
            "http://127.0.0.1:1/audit?token=synthetic-audit-credential",
        )
        log: Path = directory / "scheduler.log"
        serves: bool = serve_location or (
            serve_sensors
            and any(path.startswith("orchestration/sensors/") for path in test_case.files)
        )
        locations: dict[bool, Callable[[], AbstractContextManager[object]]] = {
            True: partial(
                location_process,
                [
                    executable,
                    "--project-dir",
                    str(project),
                    "location",
                    "serve",
                    "--server",
                    api.url,
                    "--location-id",
                    api.location_id,
                    "--target",
                    "development",
                ],
                directory / "location.log",
                directory / "location.stdout",
                env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
            ),
            False: nullcontext,
        }
        with ExitStack() as serving:
            # A project with sensors gets a serving location, which runs their functions.
            _ = serving.enter_context(locations[serves]())
            role: list[str] = {False: ["scheduler"], True: ["server", "--port", "0"]}[
                embedded_server
            ]
            process: subprocess.Popen[bytes] = serving.enter_context(
                location_process(
                    [
                        executable,
                        *role,
                        "--database-env",
                        "SQLBUILD_SCHEDULER_TEST_STORE",
                        "--config",
                        str(configuration),
                    ],
                    log,
                    directory / "scheduler.stdout",
                )
            )
            for job in (
                *(tomllib.loads(text)["name"] for text in test_case.default_job_files.values()),
                *test_case.queued,
            ):
                _ = queue_job_run(api.location_id, job)
            yield ScheduledWorker(api, project, control_store, process, log, deployment.docker)


def worker_result(worker: ScheduledWorker, test_case: WorkerExecutionTestCase) -> dict[str, Any]:
    """Run/node outcomes, Recall, claims and the physical warehouse agree."""
    api, project, control_store, process, log, _ = worker
    run: dict[str, Any] = wait_for_run(api, process, log)
    assert run["node_counts_json"] == (
        test_case.expected_node_counts or {test_case.expected_status: test_case.expected_node_count}
    ), log.read_text()
    assert run["job_key"] == "annual_orders_job"
    runs_url: str = f"{api.url}/api/locations/{api.location_id}/targets/development/runs"
    headers: dict[str, str] = {**bearer_headers(api.bearer)}
    with urlopen(
        Request(f"{runs_url}/{run['run_id']}/nodes", headers=headers), timeout=5
    ) as response:
        nodes: list[dict[str, Any]] = json.load(response)
    assert nodes[0]["node_key"] == "model:orders"
    assert nodes[0]["started_at"] is not None
    assert nodes[0]["ended_at"] is not None
    with sqlite3.connect(control_store) as control:
        assert control.execute(
            "SELECT origin FROM sqb_runs WHERE run_id=?", (run["run_id"],)
        ).fetchone() == (test_case.expected_origin,)
        assert control.execute(
            "SELECT count(*) FROM recall_events "
            "WHERE invocation_id=? AND event_type='run_launched'",
            (f"scheduler/{run['run_id']}",),
        ).fetchone() == (1,)
        contexts: list[tuple[str | None, str | None]] = control.execute(
            "SELECT external_context, origin FROM recall_invocations "
            "WHERE invocation_id LIKE 'worker/%'"
        ).fetchall()
        assert contexts, log.read_text()
        assert all(context is not None for context, _ in contexts)
        assert {origin for _, origin in contexts} == {"orchestrated"}
        printed: str = "".join(
            str(data)
            for (data,) in control.execute(
                "SELECT data FROM recall_output WHERE invocation_id LIKE 'worker/%' "
                "ORDER BY occurred_at, sequence"
            ).fetchall()
        )
        assert ("Planning from the published compiled project." not in printed) == (
            test_case.expected_compiles_again
        ), printed
        assert ("Project compile  START" in printed) == test_case.expected_compiles_again, printed
        expected_run_ids: set[str] = {
            run_id
            for (run_id,) in control.execute(
                "SELECT run_id FROM sqb_runs WHERE kind<>'group' AND ended_at IS NOT NULL"
            ).fetchall()
        }
        assert {
            json.loads(cast(str, context))["run_id"] for context, _ in contexts
        } == expected_run_ids
        assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
    with duckdb.connect(str(project / "warehouse.duckdb"), read_only=True) as warehouse:
        assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows
    return run


def running_statement(worker: ScheduledWorker, *, job_key: str | None = None) -> dict[str, Any]:
    """The worker has started the real long query, not merely entered its Python interpreter."""
    active: dict[str, Any] = wait_for_run(
        worker.api,
        worker.process,
        worker.log,
        pending=frozenset({"queued", "launched"}),
        job_key=job_key,
    )
    assert active["status"] == "running", worker.log.read_text()
    deadline: float = time.monotonic() + 15
    with sqlite3.connect(worker.control_store) as control:
        while not control.execute(
            "SELECT 1 FROM recall_artifacts WHERE CAST(content AS TEXT) LIKE ?",
            ("%range(10000000000)%",),
        ).fetchone():
            assert worker.process.poll() is None, worker.log.read_text()
            assert time.monotonic() < deadline, worker.log.read_text()
            time.sleep(0.02)
    return active


def cancel_running_statement(
    worker: ScheduledWorker, *, job_key: str | None = None, run_id: str | None = None
) -> None:
    """Wait for the real long-running query before exercising the administrative cancel command."""
    active: dict[str, Any] = running_statement(worker, job_key=job_key)
    cancelled: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "admin",
            "--database-env",
            "SQLBUILD_SCHEDULER_TEST_STORE",
            "cancel-run",
            run_id or active["run_id"],
            "--event-id",
            str(uuid4()),
            "--reason",
            "Cancel the active test statement.",
        ],
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    assert cancelled.returncode == 0, cancelled.stderr


def selected_nodes(api: SnapshotApi, run: dict[str, Any], target: str = "development") -> list[str]:
    """The node keys a run selects, read from its own nodes as its page does."""
    request: Request = Request(
        f"{api.url}/api/locations/{api.location_id}/targets/{quote(target, safe='')}"
        f"/runs/{run['run_id']}/nodes",
        headers={**bearer_headers(api.bearer)},
    )
    with urlopen(request, timeout=5) as response:
        return [node["node_key"] for node in json.load(response)]


def wait_for_run(
    api: SnapshotApi,
    process: subprocess.Popen[bytes],
    log: Path,
    *,
    pending: frozenset[str] = frozenset({"queued", "launched", "running", "unresponsive"}),
    job_key: str | None = None,
    run_id: str | None = None,
    target: str = "development",
) -> dict[str, Any]:
    """A terminal API projection must follow the scheduler's actual isolated warehouse execution."""
    request: Request = Request(
        f"{api.url}/api/locations/{api.location_id}/targets/{quote(target, safe='')}/runs",
        headers={**bearer_headers(api.bearer)},
    )
    deadline: float = time.monotonic() + 30
    current: dict[str, Any] = {"status": "queued"}
    while current["status"] in pending:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, log.read_text()
        try:
            response: Any = urlopen(request, timeout=2)
        except TimeoutError as error:
            raise AssertionError(
                f"listing runs took over 2 s; the server logged:\n{log.read_text()}"
            ) from error
        with response:
            runs: list[dict[str, Any]] = json.load(response)["runs"]
            by_job: dict[str | None, dict[str, Any]] = {run["job_key"]: run for run in runs}
            by_job[None] = next(iter(runs), current)
            by_id: dict[str | None, dict[str, Any]] = {run["run_id"]: run for run in runs}
            by_id[None] = by_job.get(job_key, current)
            current = by_id.get(run_id, current)
        time.sleep(0.02)
    return current


# Heartbeats closer than this come from a worker polling for a grant, not its 10-second loop.
GRANT_POLL_GAP: timedelta = timedelta(seconds=5)


def awaits_grant(control_store: Path, run_id: str, seconds: float) -> bool:
    """Whether the run's worker polls for a grant, three heartbeats in a row, within `seconds`."""
    beats: list[datetime] = []
    deadline: float = time.monotonic() + seconds
    while time.monotonic() < deadline and not _polling(beats):
        with sqlite3.connect(control_store) as control:
            sent: list[tuple[str]] = control.execute(
                "SELECT last_heartbeat_at FROM sqb_runs "
                "WHERE run_id=? AND last_heartbeat_at IS NOT NULL",
                (run_id,),
            ).fetchall()
        beats = sorted({*beats, *(datetime.fromisoformat(beat) for (beat,) in sent)})
        time.sleep(0.1)
    return _polling(beats)


def _polling(beats: list[datetime]) -> bool:
    return len(beats) >= 4 and all(
        later - earlier < GRANT_POLL_GAP for earlier, later in pairwise(beats[-4:])
    )


def run_and_node_status(control_store: Path, run_id: str, node_key: str) -> tuple[str, str]:
    """The run's status and its `node_key`'s, as the control store holds them now."""
    with sqlite3.connect(control_store) as control:
        return control.execute(
            "SELECT r.status, n.status FROM sqb_runs r JOIN sqb_run_nodes n "
            "ON n.run_id=r.run_id WHERE r.run_id=? AND n.node_key=?",
            (run_id, node_key),
        ).fetchone()


def claimed_worker(
    directory: Path,
    api: SnapshotApi,
    publication: dict[str, Any],
    node: str = "model:orders",
    job_key: str | None = None,
) -> ClaimedWorker:
    """Provision only the launch boundary for a `job_key` run claiming `node`; the rest is HTTP."""
    run_id: str = str(uuid4())
    claim_id: str = str(uuid4())
    token_id: str = str(uuid4())
    bearer: str = f"{token_id}.{secrets.token_hex(32)}"
    now: datetime = datetime.now(UTC)
    selection: list[str] = [node]
    request: dict[str, Any] = {
        "run_id": run_id,
        "location_id": api.location_id,
        "target": publication["target"],
        "snapshot_id": publication["snapshot_id"],
        "image_id": None,
        "kind": "job",
        "origin": "manual",
        "job_key": job_key,
        "parent_run_id": None,
        "root_run_id": run_id,
        "trigger_id": None,
        "tick_id": None,
        "rerun_of_run_id": None,
        "requested_by": "test-admin",
        "priority": 0,
        "selection": selection,
        "write_set": selection,
        "settings": {"full_refresh": True},
    }
    with sqlite3.connect(directory / ".sqlbuild/control.sqlite3") as connection:
        _ = connection.execute(
            "INSERT INTO sqb_runs (run_id,location_id,target,snapshot_id,kind,origin,job_key,"
            "root_run_id,requested_by,selection_json,request_json,write_set_digest,status,"
            "queued_at,node_counts_json,last_event_storage_id) "
            "VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (
                run_id,
                api.location_id,
                publication["target"],
                publication["snapshot_id"],
                "job",
                "manual",
                job_key,
                run_id,
                "test-admin",
                json.dumps(selection),
                json.dumps(request),
                hashlib.sha256(json.dumps(selection).encode()).hexdigest(),
                "queued",
                now.isoformat(),
                json.dumps({"pending": 1}),
                0,
            ),
        )
        _ = connection.execute(
            "INSERT INTO sqb_run_nodes (run_id,node_key,status,writes) VALUES (?,?,'pending',TRUE)",
            (run_id, node),
        )
        _ = connection.execute(
            "INSERT INTO sqb_write_claims (target,node_key,run_id) VALUES (?,?,?)",
            (publication["target"], node, run_id),
        )
        _ = connection.execute(
            "UPDATE sqb_runs SET worker_instance=?, claimed_at=?, last_heartbeat_at=? "
            "WHERE run_id=?",
            (claim_id, now.isoformat(), now.isoformat(), run_id),
        )
        _ = connection.execute(
            "INSERT INTO sqb_access_tokens "
            "(token_id,secret_hash,run_id,scope_json,created_at,expires_at) "
            "VALUES (?,?,?,?,?,?)",
            (
                token_id,
                hashlib.sha256(bearer.encode()).hexdigest(),
                run_id,
                json.dumps({"kind": "run", "run_id": run_id, "claim_id": claim_id}),
                now.isoformat(),
                (now + timedelta(hours=1)).isoformat(),
            ),
        )
    return ClaimedWorker(run_id=run_id, claim_id=claim_id, bearer=bearer)


def wait_for_sensor_phase(
    store: Path, phase: str, *, empty_runs: bool = False, timeout: float = 45
) -> dict[str, Any]:
    """Wait for real scheduler facts, optionally requiring a completed skip."""
    deadline: float = time.monotonic() + timeout
    row: tuple[str] | None = None
    while row is None:
        assert time.monotonic() < deadline, f"Sensor did not record {phase}"
        with sqlite3.connect(store) as control:
            row = control.execute(
                "SELECT fact_json FROM sqb_sensor_evaluation_events WHERE phase=? "
                "AND (? = FALSE OR fact_json->'outcome'->'run_ids'='[]') "
                "ORDER BY occurred_at DESC, evaluation_id DESC LIMIT 1",
                (phase, empty_runs),
            ).fetchone()
        time.sleep(0.05)
    return json.loads(row[0])


def sensor_calls(path: Path, fields: dict[str, Any]) -> list[dict[str, Any]]:
    """Select recorded callback invocations without inferring execution from declarations."""
    records: list[dict[str, Any]] = [json.loads(line) for line in path.read_text().splitlines()]
    return list(filter(lambda record: fields.items() <= record.items(), records))


def append_retried_fingerprints(
    *,
    adapter: Any,
    connection: Any,
    database_path: Path,
    fingerprint: Fingerprint,
    read_columns: Callable[..., Any] | None = None,
) -> None:
    """Retry the same observation without substituting its identity or live catalog."""
    del database_path
    for _attempt in range(2):
        _ = write_fingerprint(
            connection=connection,
            execute=adapter.execute,
            database=None,
            schema="main",
            fingerprint=fingerprint,
            ensure_table=False,
            render_qualified_name=adapter.render_qualified_name,
            render_framework_type=adapter.render_framework_type,
            read_columns=read_columns or adapter.get_columns,
            render_add_columns=adapter.render_add_columns,
            render_create_table_sql=adapter.render_create_fingerprint_table_sql,
        )


def append_contended_fingerprints(
    *, adapter: Any, connection: Any, database_path: Path, fingerprint: Fingerprint
) -> None:
    """Release a real SQLite write lock only after the first ALTER has failed."""
    with closing(sqlite3.connect(database_path)) as blocker:
        _ = adapter.execute(connection=connection, sql="PRAGMA busy_timeout=1")
        catalog_actions: Iterator[Callable[[], Any]] = iter(
            (lambda: blocker.execute("BEGIN IMMEDIATE"), blocker.commit)
        )

        def read_columns(**scope: Any) -> Any:
            columns: Any = adapter.get_columns(**scope)
            next(catalog_actions, lambda: None)()
            return columns

        try:
            append_retried_fingerprints(
                adapter=adapter,
                connection=connection,
                database_path=database_path,
                fingerprint=fingerprint,
                read_columns=read_columns,
            )
        finally:
            blocker.rollback()


def run_statistics_retention(directory: Path, arguments: tuple[str, ...]) -> str:
    """Run one installed server until its first retention pass, returning its stderr."""
    return run_server_until(
        directory,
        ("--no-scheduler", *arguments),
        lambda _: "sentinel_expired" not in statistics_relations(directory),
    )


def run_server_until(
    directory: Path,
    arguments: tuple[str, ...],
    finished: Callable[[str], bool],
    environment_overrides: dict[str, str] | None = None,
) -> str:
    """Run one installed server until its stderr or store satisfies `finished`, returning stderr."""
    log: Path = directory / "server.log"
    environment: dict[str, str] = os.environ.copy()
    environment.pop("SQLBUILD_CONTROL_DATABASE_URL", None)
    environment.update(environment_overrides or {})
    with log.open("wb") as stderr:
        process: subprocess.Popen[bytes] = subprocess.Popen(
            [str(Path(sys.executable).with_name("sqb")), "server", "--port", "0", *arguments],
            cwd=directory,
            env=environment,
            stdout=subprocess.DEVNULL,
            stderr=stderr,
        )
        try:
            _ = api_address(process, log)
            deadline: float = time.monotonic() + 10
            while not finished(log.read_text()):
                assert process.poll() is None, log.read_text()
                assert time.monotonic() < deadline, "server did not reach the expected state"
                time.sleep(0.05)
        finally:
            process.terminate()
            _ = process.wait(timeout=10)
    return log.read_text()


def audit_actions(directory: Path) -> tuple[str, ...]:
    """Read the synthetic retention fixture's audit actions directly, in storage order."""
    with sqlite3.connect(directory / ".sqlbuild/control.sqlite3") as connection:
        rows: list[tuple[str]] = connection.execute(
            "SELECT action FROM sqb_security_audit WHERE action LIKE 'orders.%' ORDER BY storage_id"
        ).fetchall()
    return tuple(action for (action,) in rows)


def statistics_relations(directory: Path) -> tuple[str, ...]:
    """Read the retained sample relations directly, oldest first."""
    with sqlite3.connect(directory / ".sqlbuild/control.sqlite3") as connection:
        rows: list[tuple[str]] = connection.execute(
            "SELECT relation_name FROM sqb_warehouse_statistics ORDER BY observed_at"
        ).fetchall()
    return tuple(name for (name,) in rows)


def scheduler_crash_history(directory: Path, fixture: dict[str, Any]) -> dict[str, int]:
    """SIGKILL real schedulers during catch-up; return breaches and the kill count."""
    project: Path = directory / "project"
    start: datetime = datetime.now(UTC).replace(second=0, microsecond=0) - timedelta(
        minutes=fixture["backlog_minutes"]
    )
    jobs: dict[str, str] = {
        f"orchestration/jobs/{name}.toml": (
            f'name = "{name}"\ndescription = "Build {name}."\nselect = "orders"\n'
            'schedule = { cron = "* * * * *", timezone = "UTC" }\n'
        )
        for name in fixture["jobs"]
    }
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                '[targets.development]\nschema = "main"\n'
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.', materialized table);\nSELECT 1 AS order_id\n"
            ),
        }
        | jobs,
    )
    executable: str = str(Path(sys.executable).with_name("sqb"))
    control_store: Path = directory / "control/.sqlbuild/control.sqlite3"
    environment: dict[str, str] = os.environ | {
        "SQLBUILD_SCHEDULER_TEST_STORE": f"sqlite://{control_store}"
    }
    for name in ("SQLBUILD_PLATFORM_WEBHOOK_URL", "SQLBUILD_SECURITY_AUDIT_WEBHOOK_URL"):
        _ = environment.pop(name, None)
    with snapshot_api(directory / "control") as api:
        published: subprocess.CompletedProcess[str] = subprocess.run(
            [
                executable,
                "location",
                "publish",
                "--project-dir",
                str(project),
                "--location-id",
                api.location_id,
                "--target",
                "development",
                "--server",
                api.url,
                "--generation",
                "1",
            ],
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
        assert published.returncode == 0, published.stderr
    # The triggers were published hours ago, so a backlog of minutes is due when schedulers start.
    with closing(sqlite3.connect(control_store)) as control, control:
        _ = control.execute(
            "UPDATE sqb_trigger_state SET started_at=?, next_due_at=?, last_tick_for=NULL",
            (start.strftime("%Y-%m-%dT%H:%M:%S.%fZ"),) * 2,
        )
    choices: random.Random = random.Random(fixture["seed"])
    command: list[str] = [
        executable,
        "scheduler",
        "--database-env",
        "SQLBUILD_SCHEDULER_TEST_STORE",
    ]
    kills: int = 0
    for round_index in range(fixture["rounds"]):
        processes: list[subprocess.Popen[bytes]] = [
            subprocess.Popen(
                command,
                env=environment,
                stdout=subprocess.DEVNULL,
                stderr=(directory / f"scheduler-{round_index}-{index}.log").open("wb"),
            )
            for index in range(2)
        ]
        time.sleep(choices.uniform(0.05, fixture["max_kill_delay_ms"] / 1000))
        for process in processes:
            process.kill()
            kills += int(process.wait(timeout=10) == -signal.SIGKILL)
        # A killed holder's lease would lapse after its TTL; lapse it now instead of waiting.
        with closing(sqlite3.connect(control_store, timeout=30)) as control, control:
            _ = control.execute(
                "UPDATE sqb_scheduler_lease SET expires_at='2000-01-01T00:00:00.000000Z'"
            )
    settled: datetime = datetime.now(UTC)
    with closing(sqlite3.connect(control_store, timeout=30)) as control:
        (interrupted,) = control.execute("SELECT count(*) FROM sqb_ticks").fetchone()
    with location_process(
        command, directory / "survivor.log", directory / "survivor.stdout", env=environment
    ):
        deadline: float = time.monotonic() + 60
        pending: int = 1
        while pending and time.monotonic() < deadline:
            time.sleep(0.5)
            with closing(sqlite3.connect(control_store, timeout=30)) as control:
                (pending,) = control.execute(
                    "SELECT count(*) FROM sqb_trigger_state "
                    "WHERE last_tick_for IS NULL OR last_tick_for<?",
                    (settled.replace(second=0, microsecond=0).strftime("%Y-%m-%dT%H:%M:%S.%fZ"),),
                ).fetchone()
    with closing(sqlite3.connect(control_store)) as control:
        ticks: list[tuple[str, str, str | None, str | None]] = control.execute(
            "SELECT trigger_id, scheduled_for, run_id, covered_by_run_id FROM sqb_ticks"
        ).fetchall()
        runs: set[str] = {run for (run,) in control.execute("SELECT run_id FROM sqb_runs")}
        (requested,) = control.execute(
            "SELECT count(*) FROM recall_events WHERE event_type='run_requested'"
        ).fetchone()
        (triggers,) = control.execute("SELECT count(*) FROM sqb_trigger_state").fetchone()
        duplicate_rejected: bool = True
        with suppress(sqlite3.IntegrityError):
            _ = control.execute(
                "INSERT INTO sqb_ticks (tick_id, trigger_id, scheduled_for, evaluated_at, epoch, "
                "outcome, run_id, covered_by_run_id) "
                "SELECT ?, trigger_id, scheduled_for, evaluated_at, epoch, 'skipped', NULL, NULL "
                "FROM sqb_ticks LIMIT 1",
                (str(uuid4()),),
            )
            duplicate_rejected = False
    # A minute can fall due while the survivor runs; the one due at `settled` or a later one ticks.
    latest: datetime = settled.replace(second=0, microsecond=0)
    observed: list[tuple[str, datetime]] = [
        (trigger, datetime.fromisoformat(scheduled)) for trigger, scheduled, _, _ in ticks
    ]
    newest: dict[str, datetime] = dict(sorted(observed, key=lambda tick: tick[1]))
    requesting: list[str] = list(filter(None, (run for _, _, run, _ in ticks)))
    covering: set[str] = set(filter(None, (covered for _, _, _, covered in ticks)))
    return {
        "triggers_without_ticks": triggers - len({tick[0] for tick in ticks}),
        "duplicate_ticks": len(observed) - len(set(observed)),
        "missing_latest_ticks": sum(minute < latest for minute in newest.values()),
        "off_schedule_ticks": sum(
            minute.second != 0 or minute.microsecond != 0 or minute < start
            for _, minute in observed
        ),
        "runs_without_exactly_one_tick": len(runs ^ set(requesting))
        + len(requesting)
        - len(set(requesting))
        + len(covering - runs)
        + sum((run is None) == (covered is None) for _, _, run, covered in ticks),
        "request_event_mismatch": abs(requested - len(requesting)),
        "accepted_duplicate_ticks": int(not duplicate_rejected),
        "kills": kills,
        "ticks_before_survivor": interrupted,
        "ticks": len(ticks),
    }


def publish_generation(
    project: Path, api: SnapshotApi, generation: int, target: str = "development"
) -> subprocess.CompletedProcess[str]:
    """Publish one generation of a project through the installed location command."""
    return subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "location",
            "publish",
            "--project-dir",
            str(project),
            "--location-id",
            api.location_id,
            "--target",
            target,
            "--server",
            api.url,
            "--generation",
            str(generation),
        ],
        env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )


def read_person_sql(api: SnapshotApi, session: tuple[str, str], node: str) -> tuple[int, str]:
    """A person's view.sql read of one node: the node key on success, else the denial."""
    path: str = f"/api/control/locations/{api.location_id}/targets/development/nodes/{node}/sql"
    headers: dict[str, str] = {
        "Host": "control.example.com",
        "Origin": "https://control.example.com",
        "Cookie": session[0],
        "x-sqb-csrf": session[1],
    }
    try:
        with urlopen(Request(api.url + path, headers=headers), timeout=5) as response:
            return 200, json.load(response)["node_key"]
    except HTTPError as denied:
        return denied.code, json.load(denied)["error"].split("; decision ")[0]


def tagged_model(name: str, tags: str) -> str:
    """A table model with these tags."""
    return (
        f"MODEL (description 'Synthetic {name}.', materialized table, tags [{tags}]);\n"
        "select 1 as id\n"
    )


# `--changed` compares a relation with each of its executions this close to its newest, so a
# rebuild sooner than this after a build still reports that build's edits and inputs.
ORDER_SKEW_SECONDS: float = 5.2
CHANGED_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/changed_builds")
CHANGED_JOB: str = (
    'name = "changed_orders_job"\n'
    'description = "Build what changed."\n'
    'select = "stg_orders stg_customers customer_orders"\n'
    "\n[settings]\nchanged = true\n"
)


def duckdb_rows(path: Path, sql: str) -> list[tuple[Any, ...]]:
    """Run `sql` on a DuckDB warehouse file and return its rows, once no other process holds it."""
    deadline: float = time.monotonic() + WAREHOUSE_RELEASE_TIMEOUT_SECONDS
    while True:
        try:
            with duckdb.connect(str(path)) as connection:
                return connection.execute(sql).fetchall()
        except duckdb.IOException as error:
            assert "Conflicting lock" in str(error), error
            assert time.monotonic() < deadline, error
        time.sleep(0.1)


def sqlite_rows(path: Path, sql: str) -> list[tuple[Any, ...]]:
    """Run and commit `sql` on a SQLite warehouse file and return its rows."""
    with closing(sqlite3.connect(path)) as connection, connection:
        return connection.execute(sql).fetchall()


def changed_job_files(project_toml: str) -> dict[str, str]:
    """The DuckShop changed-builds edge case with one scheduled `changed` job."""
    return {
        path.relative_to(CHANGED_FIXTURE).as_posix(): path.read_text()
        for path in sorted(CHANGED_FIXTURE.glob("sql/*/*"))
    } | {
        "orchestration/jobs/changed_orders_job.toml": CHANGED_JOB,
        "sqlbuild_project.toml": project_toml,
    }


# A cron schedule in a job or group TOML.
CRON_SCHEDULE: re.Pattern[str] = re.compile(r"\bcron\s*=")


def cron_scheduled() -> frozenset[str]:
    """Each worker test or helper writing a cron schedule as "<file>::<function or constant>", and
    each DuckShop orchestration fixture holding one as its path below the fixtures."""
    owners: set[str] = set()
    directory: Path = Path(__file__).parent
    for path in directory.rglob("*.py"):
        owners.update(
            f"{path.relative_to(directory).as_posix()}::{owner}"
            for owner in cron_owners(path.read_text())
        )
    fixtures: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
    scheduled: Iterator[Path] = filter(
        lambda path: CRON_SCHEDULE.search(path.read_text()) is not None,
        [*fixtures.rglob("*.toml"), *fixtures.rglob("*.json")],
    )
    owners.update(path.relative_to(fixtures).as_posix() for path in scheduled)
    return frozenset(owners)


def cron_owners(source: str) -> set[str]:
    """The top-level function or constant around each cron schedule in `source`; a function's
    span starts at its decorators, which hold its parametrized cases."""
    statements: list[ast.stmt] = ast.parse(source).body
    starts: list[int] = [
        min(
            [statement.lineno, *map(attrgetter("lineno"), getattr(statement, "decorator_list", []))]
        )
        for statement in statements
    ]
    return {
        _statement_label(
            statements[bisect_right(starts, source.count("\n", 0, match.start()) + 1) - 1]
        )
        for match in CRON_SCHEDULE.finditer(source)
    }


def _statement_label(statement: ast.stmt) -> str:
    """A top-level statement's name: its function or class name, else its first assigned name,
    else its line number."""
    targets: list[ast.expr] = [
        *getattr(statement, "targets", []),
        *filter(None, [getattr(statement, "target", None)]),
    ]
    names: list[object] = [
        getattr(statement, "name", None),
        *(getattr(target, "id", None) for target in targets),
    ]
    return str(next(filter(None, names), statement.lineno))


def request_job_run(worker: ScheduledWorker, job: str) -> dict[str, Any]:
    """Queue `job` through privileged administration and wait for its terminal run."""
    run_id: str = queue_job_run(worker.api.location_id, job)
    return wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)


def queue_job_run(location_id: str, job: str) -> str:
    """Queue `job` or job group through privileged administration, as a person's run: its run ID."""
    run_id: str = str(uuid4())
    requested: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "admin",
            "--database-env",
            "SQLBUILD_SCHEDULER_TEST_STORE",
            "request-run",
            location_id,
            job,
            "--target",
            "development",
            "--run-id",
            run_id,
            "--reason",
            "Build what changed",
        ],
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    assert requested.returncode == 0, requested.stderr
    return run_id


SHARED_AUDITS: Path = Path("benchmarks/duckshop/edge_cases/orchestration/shared_inline_audits.json")


def create_playground(project: Path) -> None:
    """Create the default playground project with the installed CLI."""
    created: subprocess.CompletedProcess[str] = subprocess.run(
        [str(Path(sys.executable).with_name("sqb")), "playground", str(project)],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    assert created.returncode == 0, created.stderr


def write_shared_audits(project: Path) -> None:
    """Write the DuckShop project whose models share inline and named audits."""
    write_files(project_dir=project, files=json.loads(SHARED_AUDITS.read_text())["files"])


def audit_node_keys(api: SnapshotApi, target: str) -> frozenset[str]:
    """Keys of the current snapshot's audit nodes."""
    nodes: dict[str, Any] = current_snapshot(api, target)["nodes"]
    return frozenset(filter(lambda key: nodes[key]["kind"] == "audit", nodes))


def worker_statements(control_store: Path, run_id: str) -> int:
    """Statements the run's worker invocations recorded, as the run statement read selects them."""
    with sqlite3.connect(control_store) as control:
        invocations: list[str] = [
            invocation
            for (invocation,) in control.execute(
                "SELECT invocation_id FROM invocations WHERE invocation_id LIKE 'worker/%' "
                "AND json_extract(external_context, '$.run_id') = ?",
                (run_id,),
            ).fetchall()
        ]
        assert invocations, f"run {run_id} has no worker invocation"
        return sum(
            control.execute(
                "SELECT count(*) FROM statements WHERE invocation_id=? OR invocation_id LIKE ?",
                (invocation, invocation + "/%"),
            ).fetchone()[0]
            for invocation in invocations
        )


def security_audit_rows(control_store: Path) -> int:
    """Rows in the security audit, so a test can show a request recorded nothing."""
    with sqlite3.connect(control_store) as control:
        return control.execute("SELECT count(*) FROM sqb_security_audit").fetchone()[0]


def run_sqb(project: Path, *arguments: str) -> subprocess.CompletedProcess[str]:
    """Run this environment's `sqb` on `project` without raising on failure."""
    return subprocess.run(
        [str(Path(sys.executable).with_name("sqb")), "--project-dir", str(project), *arguments],
        capture_output=True,
        text=True,
        check=False,
    )


def live_plan(project: Path, selection: list[str], *flags: str) -> subprocess.CompletedProcess[str]:
    """Run `sqb plan --json` with `flags` on the warehouse for node keys such as `model:orders`."""
    selected: list[str] = []
    for key in selection:
        selected.extend(("--select", key.split(":")[1]))
    return run_sqb(
        project, "plan", "--target", "development", "--json", "--no-color", *flags, *selected
    )


def hold_write_lock(database: Path) -> duckdb.DuckDBPyConnection:
    """Hold the warehouse's write lock, so any process that opens it fails."""
    deadline: float = time.monotonic() + 15
    while True:
        try:
            return duckdb.connect(database)
        except duckdb.IOException:
            assert time.monotonic() < deadline
            time.sleep(0.05)


LOADED_ORDER_FILES: dict[str, str] = {
    "sql/sources/loaded.yml": Path(
        "benchmarks/duckshop/edge_cases/orchestration/loaded_sources.yml"
    ).read_text(),
    **node_module_files(
        "python/nodes/loaders/loaded.py",
        Path("benchmarks/duckshop/edge_cases/orchestration/loaded_sources.py").read_text(),
    ),
    "sql/models/orders.sql": Path(
        "benchmarks/duckshop/edge_cases/orchestration/loaded_orders.sql"
    ).read_text(),
    **duckshop_orchestration("loaded_orders"),
}


CURSORLESS_GROUP: Path = Path("benchmarks/duckshop/edge_cases/orchestration/cursorless_group")


def cursorless_group_case(description: str) -> WorkerExecutionTestCase:
    """The cursorless group edge case's loaders, models, jobs and groups for a worker."""
    files: dict[str, str] = {
        "sql/sources/raw.yml": (CURSORLESS_GROUP / "sources.yml").read_text(),
        **node_module_files(
            "python/nodes/loaders/raw.py", (CURSORLESS_GROUP / "loaders.py").read_text()
        ),
        **node_module_files(
            "python/nodes/reports/refund_window.py",
            (CURSORLESS_GROUP / "refund_window.py").read_text(),
        ),
        "sql/models/order_counts.sql": (CURSORLESS_GROUP / "order_counts.sql").read_text(),
        "sql/models/payment_totals.sql": (CURSORLESS_GROUP / "payment_totals.sql").read_text(),
    }
    for folder in ("jobs", "job_groups"):
        for path in sorted((CURSORLESS_GROUP / folder).glob("*.toml")):
            files[f"orchestration/{folder}/{path.name}"] = path.read_text()
    return WorkerExecutionTestCase(
        description=description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="SELECT 1",
        expected_status="success",
        expected_rows=[],
        default_job_files={},
        files=files,
    )


def group_request(location_id: str, group: str, run_id: str) -> list[str]:
    """`sqb admin request-run` of `group` as run `run_id`, without a window."""
    return [
        str(Path(sys.executable).with_name("sqb")),
        "admin",
        "--database-env",
        "SQLBUILD_SCHEDULER_TEST_STORE",
        "request-run",
        location_id,
        group,
        "--target",
        "development",
        "--run-id",
        run_id,
        "--reason",
        "Backfill a window of the group",
        "--json",
    ]


def windowed_totals_warehouse(database: Path) -> None:
    """Orders in four batches, and an order flag that doesn't read as a number yet."""
    with duckdb.connect(str(database)) as warehouse:
        _ = warehouse.execute(
            "CREATE TABLE raw_orders AS SELECT * FROM (VALUES (11, 2), (23, 3), (37, 6), (41, 7)) "
            "t(amount, batch_id)"
        )
        _ = warehouse.execute("CREATE TABLE order_flags AS SELECT 'x' AS flag")


INTERMEDIATE_LOADER_FILES: dict[str, str] = {
    "sql/sources/shipments.yml": Path(
        "benchmarks/duckshop/edge_cases/orchestration/intermediate_loader_sources.yml"
    ).read_text(),
    **node_module_files(
        "python/nodes/loaders/shipments.py",
        Path(
            "benchmarks/duckshop/edge_cases/orchestration/intermediate_loader_sources.py"
        ).read_text(),
    ),
    "sql/models/orders.sql": Path(
        "benchmarks/duckshop/edge_cases/orchestration/intermediate_loader_orders.sql"
    ).read_text(),
    **duckshop_orchestration("loaded_orders"),
}


def without_loads(control: sqlite3.Connection, node_key: str) -> None:
    """Drop a published node's `loads` in place; its content address and the worker's check stay."""
    for node_hash, body in control.execute(
        "SELECT d.node_hash, d.body FROM sqb_node_definitions d JOIN sqb_snapshot_nodes n "
        "ON n.node_hash = d.node_hash WHERE n.node_key = ?",
        (node_key,),
    ).fetchall():
        content: dict[str, Any] = json.loads(gzip.decompress(body))
        del content["definition"]["loads"]
        _ = control.execute(
            "UPDATE sqb_node_definitions SET body = ? WHERE node_hash = ?",
            (gzip.compress(json.dumps(content).encode()), node_hash),
        )


def run_write_set(control_store: Path, run_id: str) -> frozenset[str]:
    """The frozen write set a run's request recorded."""
    with closing(sqlite3.connect(control_store)) as control:
        (request,) = control.execute(
            "SELECT request_json FROM sqb_runs WHERE run_id=?", (run_id,)
        ).fetchone()
    return frozenset(json.loads(request)["write_set"])


def create_raw_orders(warehouse: Path) -> None:
    """The source table a changed job's model reads."""
    with duckdb.connect(str(warehouse)) as connection:
        _ = connection.execute(
            "CREATE TABLE main.raw_orders AS SELECT CAST(1 AS BIGINT) AS order_id"
        )


def plan_from_copy(
    tmp_path: Path,
    project: Path,
    selection: list[str],
    settings: dict[str, object],
    *,
    synced: tuple[str, ...] = ("catalog", "consumption", "fingerprints", "observations"),
) -> tuple[subprocess.CompletedProcess[str], dict[str, Any]]:
    """Sync `project` to a location, lock its warehouse, then plan `selection` from the copy once
    the `synced` state tables have synced.

    Returns the refused live plan run while the lock was held and the location's plan document.
    """
    control: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
    log: Path = tmp_path / "location.log"
    started: datetime = datetime.now(UTC)
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        _ = wait_for_generation(api, "development", 1, location, log)
        _ = wait_for_warehouse_sync_health(
            api,
            {"failure": None, "tables": list(synced)},
            location,
            log,
            after=started,
        )
        lock: duckdb.DuckDBPyConnection = hold_write_lock(project / "warehouse.db")
        try:
            refused: subprocess.CompletedProcess[str] = live_plan(project, selection)
            request_id: str = request_plan(control, selection, settings)
            result: dict[str, Any] = wait_for_location_work(api, request_id, location, log)
        finally:
            lock.close()
    outcome: dict[str, Any] = result["result_json"]["outcome"]
    assert outcome["kind"] == "plan", outcome
    return refused, outcome["document"]


INCREMENTAL_MOVE_HEADER: str = (
    "materialized incremental, incremental_strategy append, cursor ordered_at, "
    "cursor_type timestamp, cursor_grain second"
)
_MOVED_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n[connections.local]\ndatabase = "warehouse.db"\n'
        '[targets.development]\nschema = "main"\n'
    ),
    "sql/seeds/raw_orders.csv": "id,ordered_at\n1,2026-01-01 00:00:00\n2,2026-01-01 01:00:00\n",
    "sql/seeds/raw_orders.yml": (
        "seeds:\n  - name: raw_orders\n    description: Raw orders.\n    columns:\n"
        "      - name: id\n        type: INTEGER\n"
        "      - name: ordered_at\n        type: TIMESTAMP\n"
    ),
}


def _orders_model(header: str, extra: str = "", where: str = "") -> str:
    return (
        f'MODEL (description "Orders.", {header}{extra});\n\n'
        f'SELECT id, ordered_at FROM __seed("raw_orders")\n{where}'
    )


def moved_model_plans(
    tmp_path: Path, header: str, *, moved_builds: int, dropped_types: tuple[str, ...]
) -> list[tuple[str, bool, list[str], str, str | None]]:
    """Build `orders_old`, rename it to `orders_new` with `migrate_from` and build that
    `moved_builds` times, drop the old name outside SQLBuild when it is one of `dropped_types`,
    and edit the model.

    Returns the migration decision, whether it completed, the warning codes, the old-name view
    entry as JSON and its action, from a live plan and from the location's plan of the synced copy.
    """
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files={**_MOVED_PROJECT_FILES, "sql/models/orders_old.sql": _orders_model(header)},
    )
    built: subprocess.CompletedProcess[str] = run_sqb(project, "build", "--target", "development")
    assert built.returncode == 0, built.stderr
    (project / "sql/models/orders_old.sql").unlink()
    moved: str = "sql/models/orders_new.sql"
    write_files(
        project_dir=project, files={moved: _orders_model(header, ", migrate_from orders_old")}
    )
    for _ in range(moved_builds):
        built = run_sqb(project, "build", "--target", "development")
        assert built.returncode == 0, built.stderr
    with duckdb.connect(project / "warehouse.db") as warehouse:
        drops: list[tuple[str]] = warehouse.execute(
            "SELECT 'DROP ' || CASE table_type WHEN 'VIEW' THEN 'VIEW' ELSE 'TABLE' END "
            "|| ' main.orders_old' FROM information_schema.tables WHERE table_name = 'orders_old' "
            "AND list_contains(?, table_type)",
            [list(dropped_types)],
        ).fetchall()
        for (drop,) in drops:
            _ = warehouse.execute(drop)
    write_files(
        project_dir=project,
        files={moved: _orders_model(header, ", migrate_from orders_old", "WHERE id > 0\n")},
    )
    live_run: subprocess.CompletedProcess[str] = live_plan(project, ["model:orders_new"])
    live: dict[str, Any] = json.loads(live_run.stdout)
    _, preview = plan_from_copy(
        tmp_path,
        project,
        ["model:orders_new"],
        {},
        synced=(
            "catalog",
            "consumption",
            "fingerprints",
            "observations",
            "migrations",
            "old_name_views",
        ),
    )
    plans: list[tuple[str, bool, list[str], str, str | None]] = []
    for document in (live, preview):
        migration: dict[str, Any] = document["migrations"][0]
        codes: list[str] = list(
            filter(None, (warning.get("code") for warning in document["warnings"]))
        )
        old_name: dict[str, Any] = dict(migration["old_name"] or {})
        plans.append(
            (
                migration["decision"],
                migration["completed_at"] is not None,
                codes,
                json.dumps(old_name, sort_keys=True),
                old_name.get("action"),
            )
        )
    return plans


def changed_build_and_plan_from_copy(
    tmp_path: Path, project: Path, selection: list[str]
) -> tuple[dict[str, Any], dict[str, Any]]:
    """Serve `project` until its first sync completes.

    Returns the changed build the location published after that sync and the location's
    `--changed` plan of `selection` from the same synced copy.
    """
    control: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
    log: Path = tmp_path / "location.log"
    started: datetime = datetime.now(UTC)
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        _ = wait_for_generation(api, "development", 1, location, log)
        synced: datetime = max(
            datetime.fromisoformat(report["received_at"])
            for report in wait_for_warehouse_sync_health(
                api,
                {"failure": None, "tables": ["catalog", "consumption", "fingerprints"]},
                location,
                log,
                after=started,
            )
        )
        deadline: float = time.monotonic() + 45
        published: tuple[str, str] | None = None
        while published is None or datetime.fromisoformat(published[0]) <= synced:
            assert location.poll() is None, log.read_text()
            assert time.monotonic() < deadline, log.read_text()
            time.sleep(0.05)
            with closing(sqlite3.connect(control)) as database:
                published = database.execute(
                    "SELECT reported_at, report_json FROM sqb_changed_builds"
                ).fetchone()
        request_id: str = request_plan(control, selection, {"changed": True})
        result: dict[str, Any] = wait_for_location_work(api, request_id, location, log)
    outcome: dict[str, Any] = result["result_json"]["outcome"]
    assert outcome["kind"] == "plan", outcome
    return json.loads(published[1]), outcome["document"]


@contextmanager
def served_copy(tmp_path: Path, project: Path) -> Iterator[ServedCopy]:
    """Serve `project` from a location, yielding it once its first sync completes."""
    log: Path = tmp_path / "location.log"
    started: datetime = datetime.now(UTC)
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        _ = wait_for_generation(api, "development", 1, location, log)
        _ = wait_for_warehouse_sync_health(
            api,
            {"failure": None, "tables": ["catalog", "consumption", "fingerprints"]},
            location,
            log,
            after=started,
        )
        yield ServedCopy(api, location, tmp_path / "control/.sqlbuild/control.sqlite3", log)


def plan_each(
    served: ServedCopy,
    requests: list[tuple[list[str], dict[str, object]]],
    fresh: frozenset[int] = frozenset(),
) -> list[dict[str, Any]]:
    """Plan each request at the served location, returning the plan documents in order.

    The requests at the `fresh` positions are Plan again, which plans anew instead of reusing.
    """
    documents: list[dict[str, Any]] = []
    for position, (selection, settings) in enumerate(requests):
        request_id: str = request_plan(served.control, selection, settings, fresh=position in fresh)
        result: dict[str, Any] = wait_for_location_work(
            served.api, request_id, served.location, served.log
        )
        outcome: dict[str, Any] = result["result_json"]["outcome"]
        assert outcome["kind"] == "plan", outcome
        documents.append(outcome["document"])
    return documents


def plans_from_copy(
    tmp_path: Path,
    project: Path,
    requests: list[tuple[list[str], dict[str, object]]],
    fresh: frozenset[int] = frozenset(),
) -> list[dict[str, Any]]:
    """Serve `project` until its first sync completes, then plan each request from the copy."""
    with served_copy(tmp_path, project) as served:
        return plan_each(served, requests, fresh)


def changed_runs(plan: dict[str, Any]) -> tuple[str, ...]:
    """The nodes a changed plan runs."""
    return tuple(run["node"] for run in plan["changed"]["runs"])


def changed_build_report(plan: dict[str, Any]) -> dict[str, list[str]]:
    """What a changed build of `plan` reports, sorted: each node it runs once, in its first list.

    Never built, then loads, then Python nodes; the rest of its changed runs are changed or
    downstream by whether an upstream run carries them.
    """
    first_models: list[dict[str, Any]] = list(
        filter(lambda row: row["reason"] == "first_run", plan["models"])
    )
    first_seeds: list[dict[str, Any]] = list(
        filter(lambda row: row["reason"] == "first_run", plan["seeds"])
    )
    never_built: list[str] = [
        *(f"model:{row['name']}" for row in first_models),
        *(f"seed:{row['name']}" for row in first_seeds),
    ]
    loads: list[str] = [f"{load['kind']}:{load['name']}" for load in plan["source_loads"]]
    python_assets: list[str] = [f"{node['kind']}:{node['name']}" for node in plan["python_nodes"]]
    listed: set[str] = {*never_built, *loads, *python_assets}
    runs: list[dict[str, Any]] = list(
        filter(lambda run: run["node"] not in listed, plan["changed"]["runs"])
    )
    changed: list[dict[str, Any]] = list(filter(lambda run: run["downstream_of"] is None, runs))
    downstream: list[dict[str, Any]] = list(
        filter(lambda run: run["downstream_of"] is not None, runs)
    )
    return {
        "never_built": sorted(never_built),
        "loads": sorted(loads),
        "python_assets": sorted(python_assets),
        "changed": sorted(run["node"] for run in changed),
        "downstream": sorted(run["node"] for run in downstream),
    }


def will_run_count(plan: dict[str, Any]) -> int:
    """How many nodes `plan` runs: its `--changed` runs, its loads and its Python nodes."""
    return len(plan["changed"]["runs"]) + len(plan["source_loads"]) + len(plan["python_nodes"])


EVERY_REASON_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/changed_builds_every_reason")


def every_reason_files(project_toml: str) -> dict[str, str]:
    """The DuckShop edge case running a node for each changed-build reason, plus `project_toml`."""
    return {
        path.relative_to(EVERY_REASON_FIXTURE).as_posix(): path.read_text()
        for path in sorted(EVERY_REASON_FIXTURE.rglob("*.*"))
    } | {"sqlbuild_project.toml": project_toml}


FAN_OUT_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/changed_builds_python_fan_out")
FAN_OUT_RATES: str = "python/nodes/shared/rates.py"
FAN_OUT_ASSET: Path = Path("python/nodes/scoring/score_orders")


def fan_out_rates(rows: int, step: int) -> dict[str, str]:
    """The shared helper's file with `rows` rates, each `step` above its row number."""
    rates: str = "".join(f'        "region_{row:05d}": {row + step},\n' for row in range(rows))
    template: str = (FAN_OUT_FIXTURE / FAN_OUT_RATES).read_text()
    return {FAN_OUT_RATES: template.replace('        "region_00000": 100,\n', rates)}


def fan_out_files(project_toml: str, assets: int, rows: int) -> dict[str, str]:
    """The DuckShop fan-out edge case with `assets` copies of its asset and `rows` rates."""
    files: dict[str, str] = {
        path.relative_to(FAN_OUT_FIXTURE).as_posix(): path.read_text()
        for path in sorted(FAN_OUT_FIXTURE.rglob("*.py"))
    }
    for copy in range(assets):
        name: str = f"score_orders_{copy:03d}"
        for module in ("__init__.py", "asset.py"):
            files[(FAN_OUT_ASSET.with_name(name) / module).as_posix()] = files[
                (FAN_OUT_ASSET / module).as_posix()
            ].replace("score_orders", name)
    return files | fan_out_rates(rows, 0) | {"sqlbuild_project.toml": project_toml}


def failed_load(tmp_path: Path, project: Path) -> tuple[dict[str, Any], int, str]:
    """Serve `project` until its first load fails: its health, snapshot API status and log."""
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        report: dict[str, Any] = wait_for_location_health(
            api, "development", {"kind": "compile_failed"}, location, log
        )
        with pytest.raises(HTTPError) as missing:
            _ = current_snapshot(api, "development")
    return report["report"]["health"], missing.value.code, log.read_text()


def provider_secrets_health(tmp_path: Path, project: Path) -> tuple[dict[str, Any], str]:
    """Serve `project` until it reports which providers miss secrets: that health and the log."""
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        report: dict[str, Any] = wait_for_location_health(
            api, "development", {"kind": "provider_secrets"}, location, log
        )
    return report["report"]["health"], log.read_text()


def plan_before_sync(
    tmp_path: Path,
    project: Path,
    settings: dict[str, object],
    selection: tuple[str, ...] = (),
) -> tuple[dict[str, Any], str]:
    """Serve `project` until it publishes, then plan from its copy without waiting for a sync."""
    control: Path = tmp_path / "control/.sqlbuild/control.sqlite3"
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(tmp_path / "control") as api,
        location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--project-dir",
                str(project),
                "location",
                "serve",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "dev",
            ],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as location,
    ):
        _ = wait_for_generation(api, "dev", 1, location, log)
        request_id: str = request_plan(control, list(selection), settings)
        result: dict[str, Any] = wait_for_location_work(api, request_id, location, log)
    return result["result_json"]["outcome"], log.read_text()


def development_environment(extra: dict[str, str], unset: frozenset[str]) -> dict[str, str]:
    """This environment with `extra` and `TERM=xterm`, less `unset` and the platform webhook."""
    environment: dict[str, str] = dict(os.environ) | {"TERM": "xterm"} | extra
    dropped: frozenset[str] = unset | {"SQLBUILD_PLATFORM_WEBHOOK_URL"}
    return dict(filter(lambda item: item[0] not in dropped, environment.items()))


def start_development_on_terminal(
    project: Path, arguments: list[str], environment: dict[str, str]
) -> tuple[int, subprocess.Popen[bytes]]:
    """`sqb dev` for `project` on a new 80x24 controlling terminal: its controller, the process."""
    terminal, attached = pty.openpty()
    termios.tcsetwinsize(attached, (24, 80))
    process: subprocess.Popen[bytes] = subprocess.Popen(
        [
            str(Path(sys.executable).with_name("sqb")),
            "dev",
            "--project-dir",
            str(project),
            "--port",
            "0",
            *arguments,
        ],
        stdin=attached,
        stdout=attached,
        stderr=attached,
        env=environment,
        start_new_session=True,
        preexec_fn=_take_terminal,
    )
    os.close(attached)
    return terminal, process


def _take_terminal() -> None:
    """In the child, after `setsid`: the terminal on stdin becomes the session's terminal."""
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)


def drain_terminal(terminal: int) -> str:
    """What is left to read on `terminal` once its process has exited."""
    written: bytes = b""
    with suppress(OSError):
        while select.select([terminal], [], [], 0.2)[0] and (chunk := os.read(terminal, 65536)):
            written += chunk
    return written.decode(errors="replace")


def _command_line(process_directory: Path) -> str:
    """A `/proc/<pid>` directory's command line, empty once the process is gone."""
    with suppress(OSError):
        return (process_directory / "cmdline").read_bytes().replace(b"\0", b" ").decode()
    return ""


def processes_naming(project: Path) -> list[str]:
    """`<pid> <command line>` of every running process whose command line names `project`."""
    running: list[Path] = list(filter(lambda entry: entry.name.isdigit(), Path("/proc").iterdir()))
    commands: list[str] = [f"{entry.name} {_command_line(entry)}" for entry in running]
    return list(filter(lambda command: str(project) in command, commands))


def reap_development(process: subprocess.Popen[bytes], project: Path) -> list[str]:
    """Kill `process` if it still runs, then any process left naming `project`; return those."""
    process.kill()
    _ = process.wait(timeout=5)
    time.sleep(0.5)
    left: list[str] = processes_naming(project)
    for line in left:
        with suppress(ProcessLookupError):
            os.kill(int(line.split()[0]), signal.SIGKILL)
    return left


def statement_started(control: Path) -> bool:
    """Whether a worker has sent the endless `range(10000000000)` statement to the warehouse."""
    with sqlite3.connect(control) as store:
        return (
            store.execute(
                "SELECT 1 FROM recall_artifacts WHERE CAST(content AS TEXT) LIKE ?",
                ("%range(10000000000)%",),
            ).fetchone()
            is not None
        )


# DuckDB whose statement cancellation leaves a mark, so a test sees the cancel path run.
CANCEL_MARKING_ADAPTER: str = (
    "import os\nfrom pathlib import Path\n"
    "from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter\n\n\n"
    "class DuckDbCancelMarkingAdapter(DuckDbAdapter):\n"
    "    adapter_name = 'duckdb_cancel_marking'\n\n"
    "    def interrupt_connection(self, connection):\n"
    "        with Path(os.environ['ORDERS_CANCELS']).open('a') as cancels:\n"
    "            cancels.write(f'{os.getpid()}\\n')\n"
    "        return super().interrupt_connection(connection)\n"
)

# A model whose one statement runs until it is cancelled.
ENDLESS_ORDERS: str = (
    "MODEL (description 'Typed orders.',\n"
    "  columns (order_id (type INTEGER), amount (type BIGINT)),\n"
    ");\n\n"
    "SELECT CAST(1 AS INTEGER) AS order_id, CAST(sum(sin(value)) AS BIGINT) AS amount\n"
    "FROM range(10000000000) t(value)\n"
)


def endless_build_files(project_toml: str) -> dict[str, str]:
    """A dev project whose job runs one endless statement on a DuckDB that marks its cancels."""
    return PUBLISHABLE_FILES | {
        "sqlbuild_project.toml": project_toml.replace(
            'adapter = "duckdb"', 'adapter = "duckdb_cancel_marking"'
        ),
        "python/adapters/duckdb_cancel_marking.py": CANCEL_MARKING_ADAPTER,
        "sql/models/orders.sql": ENDLESS_ORDERS,
        **duckshop_orchestration("development_orders"),
    }


def request_development_run(project: Path, environment: dict[str, str]) -> tuple[Path, str]:
    """Queue `annual_orders_job` in `project`'s running `sqb dev`: its control store and the run."""
    control: Path = project / ".sqlbuild/control.sqlite3"
    run_id: str = str(uuid4())
    with closing(sqlite3.connect(control)) as store:
        (location_id,) = store.execute(
            "SELECT location_id FROM sqb_development_locations"
        ).fetchone()
    requested: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "admin",
            "request-run",
            str(location_id),
            "annual_orders_job",
            "--target",
            "development",
            "--run-id",
            run_id,
            "--reason",
            "A build to stop",
        ],
        env=environment | {"SQLBUILD_CONTROL_DATABASE_URL": str(control)},
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    assert requested.returncode == 0, requested.stderr
    return control, run_id


def development_run_state(control: Path, run_id: str) -> tuple[str, list[str]]:
    """The run's status and the nodes it still holds write claims on."""
    with closing(sqlite3.connect(control)) as store:
        (status,) = store.execute(
            "SELECT status FROM sqb_runs WHERE run_id = ?", (run_id,)
        ).fetchone()
        claims: list[str] = [
            node
            for (node,) in store.execute(
                "SELECT node_key FROM sqb_write_claims WHERE run_id = ?", (run_id,)
            ).fetchall()
        ]
    return status, claims


def uncooperative_worker_pid(worker: ScheduledWorker) -> int:
    """The process ID the uncooperative launcher's worker writes once it has started."""
    pidfile: Path = worker.project / "worker.pid"
    deadline: float = time.monotonic() + 15
    while not (pidfile.exists() and pidfile.read_text()):
        assert worker.process.poll() is None, worker.log.read_text()
        assert time.monotonic() < deadline, worker.log.read_text()
        time.sleep(0.02)
    return int(pidfile.read_text())


def request_identified_run(
    executable: str, project: Path, identity: str, environment: dict[str, str]
) -> str:
    """Request a run of `annual_orders_job` from the development store; its run ID."""
    run_id: str = str(uuid4())
    requested: subprocess.CompletedProcess[str] = subprocess.run(
        [
            executable,
            "--project-dir",
            str(project),
            "admin",
            "request-run",
            identity,
            "annual_orders_job",
            "--target",
            "development",
            "--run-id",
            run_id,
            "--reason",
            "Development secret reload",
        ],
        env=environment,
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    assert requested.returncode == 0, requested.stderr
    return run_id


def linked_project(project: Path) -> Path:
    """A symlink to the project, beside it."""
    link: Path = project.with_name(f"{project.name}_link")
    link.symlink_to(project, target_is_directory=True)
    return link


def latest_redraw(shown: str) -> str:
    """The rows the live screen drew last, uncoloured: everything after its last clear."""
    return re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", shown.rsplit("\x1b[J", 1)[-1])


def worker_printed(control_store: Path, run_id: str) -> tuple[str, frozenset[str]]:
    """What the run's workers printed, both streams in order, and their Recall event types."""
    invocations: str = (
        "SELECT invocation_id FROM recall_invocations WHERE invocation_id LIKE 'worker/%' "
        "AND json_extract(external_context, '$.run_id')=?"
    )
    with sqlite3.connect(control_store) as control:
        printed: str = "".join(
            data
            for (data,) in control.execute(
                "SELECT CAST(data AS TEXT) FROM recall_output "
                f"WHERE invocation_id IN ({invocations}) ORDER BY occurred_at, sequence",
                (run_id,),
            ).fetchall()
        )
        events: frozenset[str] = frozenset(
            event_type
            for (event_type,) in control.execute(
                "SELECT DISTINCT event_type FROM recall_events "
                f"WHERE invocation_id IN ({invocations})",
                (run_id,),
            ).fetchall()
        )
    return printed, events


def launch_adhoc(worker: ScheduledWorker, command: list[str]) -> dict[str, Any]:
    """Launch `command` as an admin's ad-hoc run on `worker`'s location: the run once it ends."""
    run_id: str = request_adhoc(worker, command)
    return wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)


def request_adhoc(worker: ScheduledWorker, command: list[str]) -> str:
    """Request `command` as an admin's ad-hoc run without waiting for it: its run ID."""
    admin: dict[str, Any] = provision_person(
        worker.control_store.parent.parent, "create-user", "orders-admin"
    )
    session: tuple[str, str] = person_login(worker.api, admin["name"])
    run_id: str = str(uuid4())
    assert person_request(
        worker.api,
        "/api/control/runs/adhoc",
        body={
            "location_id": worker.api.location_id,
            "target": "development",
            "run_id": run_id,
            "command": command,
            "reason": "Check the worker's output",
            "priority": 0,
        },
        session=session,
    ) == {"applied": True}
    return run_id


def report_worker_change(api: SnapshotApi, claim: ClaimedWorker, change: dict[str, Any]) -> None:
    """Report `change` as the claimed worker would, over its run-scoped API."""
    request: Request = Request(
        f"{api.url}/api/runs/{claim.run_id}/events",
        data=json.dumps(
            {
                "event_id": str(uuid4()),
                "run_id": claim.run_id,
                "claim_id": claim.claim_id,
                "change": change,
            }
        ).encode(),
        headers={**bearer_headers(claim.bearer), "Content-Type": "application/json"},
        method="POST",
    )
    with urlopen(request, timeout=5) as response:
        assert response.status == 200, response.read()


def run_event_times(
    control_store: Path, run_id: str, event_types: frozenset[str]
) -> list[tuple[str, datetime]]:
    """The run's scheduler and worker events of `event_types` and when each happened, in order."""
    with sqlite3.connect(control_store) as control:
        return [
            (event_type, datetime.fromisoformat(occurred_at))
            for (event_type, occurred_at) in control.execute(
                "SELECT event_type, occurred_at FROM recall_events "
                "WHERE (invocation_id=? OR invocation_id IN ("
                "SELECT invocation_id FROM recall_invocations WHERE invocation_id LIKE 'worker/%' "
                "AND json_extract(external_context, '$.run_id')=?)) "
                f"AND event_type IN ({','.join('?' * len(event_types))}) "
                "ORDER BY julianday(occurred_at), storage_id",
                (f"scheduler/{run_id}", run_id, *sorted(event_types)),
            ).fetchall()
        ]


# A loader after the items tagged `fulfilment`, which a `+raw_steps` reload runs as ingress.
INGRESS_JOB_SETTINGS: str = "\n[settings]\nreload = true\n"
INGRESS_LOADER_FILES: dict[str, str] = {
    "python/nodes/ready/asset.py": (
        "from sqlbuild.assets import asset\n"
        "from sqlbuild.refs import tag\n\n\n"
        '@asset(depends_on=tag("fulfilment"))\n'
        "def ready(ctx):\n"
        '    """Wait for every step."""\n'
    ),
    "python/nodes/loads/fetch_steps/loader.py": (
        "from sqlbuild.loaders import loader\n"
        "from python.nodes.ready.asset import ready\n"
        "\n"
        "\n"
        "@loader(depends_on=[ready], write_strategy='replace', "
        "columns=[{'name': 'step', 'type': 'BIGINT'}])\n"
        "def fetch_steps(ctx):\n"
        '    """Fetch the steps."""\n'
        '    return [{"step": 1}]\n'
    ),
    "python/nodes/loads/raw_steps/loader.py": (
        "from sqlbuild.loaders import loader\n"
        "from python.nodes.ready.asset import ready\n"
        "from python.nodes.loads.fetch_steps.loader import fetch_steps\n"
        "\n"
        "\n"
        "@loader(write_strategy='replace', depends_on=[fetch_steps])\n"
        "def raw_steps(ctx):\n"
        '    """Load the steps."""\n'
        '    return [{"step": 1}]\n'
    ),
    "python/nodes/loads/__init__.py": (
        "from .fetch_steps.loader import fetch_steps\nfrom .raw_steps.loader import raw_steps\n"
    ),
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_steps\n    description: Steps.\n    managed: true\n"
    ),
}


@contextmanager
def outage_server(directory: Path, database_url: str) -> Iterator[tuple[str, Path]]:
    """`sqb server` over a control database it may not reach yet, from the moment it listens."""
    directory.mkdir(parents=True)
    log: Path = directory / "server.log"
    environment: dict[str, str] = os.environ.copy()
    environment.pop("SQLBUILD_PLATFORM_WEBHOOK_URL", None)
    environment.pop("SQLBUILD_SECURITY_AUDIT_WEBHOOK_URL", None)
    environment["XDG_STATE_HOME"] = str(directory / "state")
    environment["SQLBUILD_CONTROL_DATABASE_URL"] = database_url
    with log.open("wb") as stderr:
        process: subprocess.Popen[bytes] = subprocess.Popen(
            [str(Path(sys.executable).with_name("sqb")), "server", "--port", "0", "--no-scheduler"],
            cwd=directory,
            env=environment,
            stdout=subprocess.DEVNULL,
            stderr=stderr,
        )
        try:
            yield listening_address(process, log), log
        finally:
            process.terminate()
            try:
                _ = process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                _ = process.wait(timeout=5)


def listening_address(process: subprocess.Popen[bytes], log: Path) -> str:
    """The address a server answers on before its control database is open."""
    deadline: float = time.monotonic() + 10
    while "Control API listening: " not in log.read_text():
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, "the server did not start listening"
        time.sleep(0.02)
    return "http://" + log.read_text().partition("Control API listening: ")[2].splitlines()[0]


def http_reply(url: str) -> tuple[int, dict[str, str], str]:
    """A GET's status, headers and body text, whatever the status."""
    try:
        with urlopen(url, timeout=10) as response:
            return (
                response.status,
                {key.lower(): value for key, value in response.headers.items()},
                response.read().decode(),
            )
    except HTTPError as error:
        return (
            error.code,
            {key.lower(): value for key, value in error.headers.items()},
            error.read().decode(),
        )


def health_report(url: str) -> dict[str, Any]:
    """The server's health report, which it answers with 200 or 503."""
    report: dict[str, Any] = json.loads(http_reply(f"{url}/api/health")[2])
    return report


def wait_for_health(
    url: str, wanted: Callable[[dict[str, Any]], bool], seconds: float
) -> dict[str, Any]:
    """The first health report `wanted` accepts, read every half second."""
    deadline: float = time.monotonic() + seconds
    report: dict[str, Any] = health_report(url)
    while not wanted(report) and time.monotonic() < deadline:
        time.sleep(0.5)
        report = health_report(url)
    assert wanted(report), f"health never became what was wanted: {report}"
    return report


def control_database_row(report: dict[str, Any]) -> dict[str, Any]:
    """The control database's row of a health report, by what anyone may see of it."""
    rows: dict[str, dict[str, Any]] = {row["component"]: row for row in report["components"]}
    row: dict[str, Any] = rows["control_database"]
    return {"status": row["status"], "reason": row["reason"], "case": row.get("case")}


def free_port() -> int:
    """A local port nothing listens on yet."""
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port: int = probe.getsockname()[1]
    return port


@contextmanager
def forwarded_port(port: int, target: tuple[str, int]) -> Iterator[None]:
    """Accept on `port` and relay every connection to `target` until the block ends."""
    listener: socket.socket = socket.create_server(("127.0.0.1", port))
    stop: threading.Event = threading.Event()

    def relay(source: socket.socket, sink: socket.socket) -> None:
        with suppress(OSError):
            while chunk := source.recv(65536):
                sink.sendall(chunk)
        with suppress(OSError):
            sink.shutdown(socket.SHUT_WR)

    def accept() -> None:
        listener.settimeout(0.2)
        while not stop.is_set():
            try:
                client, _ = listener.accept()
            except TimeoutError:
                continue
            upstream: socket.socket = socket.create_connection(target)
            threading.Thread(target=relay, args=(client, upstream), daemon=True).start()
            threading.Thread(target=relay, args=(upstream, client), daemon=True).start()

    acceptor: threading.Thread = threading.Thread(target=accept, daemon=True)
    acceptor.start()
    try:
        yield
    finally:
        stop.set()
        acceptor.join(timeout=2)
        listener.close()


def runtime_sink_totals(
    project: Path, settled: Callable[[dict[str, Any]], bool], seconds: float
) -> dict[str, Any]:
    """The location interpreter's sink totals, asked every half second until `settled`."""
    child: subprocess.Popen[str] = subprocess.Popen(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "runtime",
            "--server",
            "http://127.0.0.1:9",
            "--location-id",
            str(uuid4()),
            "--target",
            "development",
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        cwd=project,
    )
    stdin, stdout = cast(Any, child.stdin), cast(Any, child.stdout)

    def ask() -> dict[str, Any]:
        stdin.write('{"sink_deliveries": {}}\n')
        stdin.flush()
        reply: dict[str, Any] = json.loads(stdout.readline())
        return reply

    deadline: float = time.monotonic() + seconds
    totals: dict[str, Any] = ask()
    while not settled(totals) and time.monotonic() < deadline:
        time.sleep(0.5)
        totals = ask()
    stdin.close()
    child.wait(timeout=60)
    return totals


def runtime_plan_project(tmp_path: Path, files: dict[str, str], copy: dict[str, object]) -> Path:
    """`files` as a project whose warehouse has `prod.orders`.

    Its synced `copy` and a written plan stop marker, `stopped`, sit beside it.
    """
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=files)
    with duckdb.connect(project / "warehouse.duckdb") as warehouse:
        _ = warehouse.execute("CREATE SCHEMA prod; CREATE TABLE prod.orders AS SELECT 7 AS amount")
    _ = (tmp_path / "copy.json").write_text(json.dumps(copy))
    _ = (tmp_path / "stopped").write_text("")
    return project


def runtime_plan_shared(project: Path) -> dict[str, object]:
    """The fields every runtime plan request carries, planning `project` from its synced copy."""
    return {
        "copy": str(project.parent / "copy.json"),
        "version": "v1",
        "consumption": False,
        "project_dir": str(project),
        "target": "development",
    }


def runtime_plan_member(project: Path, command: list[str]) -> dict[str, object]:
    """One plan's own request fields: `command`, with nothing selected, pinned or upstream."""
    return {
        "argv": ["--project-dir", str(project), *command],
        "select": [],
        "jobs": {},
        "given": [],
        "upstream": [],
    }


def runtime_plan_document(reply: dict[str, Any]) -> tuple[object, dict[str, object]]:
    """A runtime plan reply's exit code and plan document, without the document's timings."""
    document: dict[str, object] = json.loads(reply["output"])
    del document["timings"]
    return reply["exit_code"], document


def location_runtime(
    project: Path, requests: list[dict[str, object]]
) -> subprocess.CompletedProcess[str]:
    """A location runtime of `project` that was sent `requests` in turn, then closed its input."""
    return subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "runtime",
            "--server",
            "http://127.0.0.1:1",
            "--location-id",
            str(uuid4()),
            "--target",
            "development",
        ],
        input="".join(json.dumps(request) + "\n" for request in requests),
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )


def runtime_plan_replies(
    project: Path, request: dict[str, object]
) -> tuple[list[dict[str, object]], dict[str, Any], str]:
    """The location runtime's `plan_progress` lines for `request`, its reply, and its stderr."""
    runtime: subprocess.CompletedProcess[str] = location_runtime(project, [request])
    lines: list[str] = runtime.stdout.splitlines()
    progress: list[dict[str, object]] = [json.loads(line)["plan_progress"] for line in lines[:-1]]
    return progress, json.loads(lines[-1]), runtime.stderr


def live_log_execution(description: str, steps: str) -> WorkerExecutionTestCase:
    """A queued `steps_job` running the asset `steps` defines, for live-log tests."""

    return WorkerExecutionTestCase(
        description=description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="",
        expected_status="",
        expected_rows=[],
        files=node_module_files("python/nodes/steps.py", steps),
        default_job_files={
            "orchestration/jobs/steps_job.toml": (
                'name = "steps_job"\ndescription = "Run the steps."\nselect = "stream_steps"\n'
            )
        },
    )


def stored_node_logs(control_store: Path, run_id: str, node_key: str) -> list[tuple[str, str]]:
    """The `ctx.log` lines stored for `node_key` in run `run_id`, as level and message."""

    with sqlite3.connect(control_store) as control:
        return control.execute(
            "SELECT level, message FROM sqb_run_node_logs WHERE run_id=? AND node_key=? "
            "ORDER BY logged_at, event_id",
            (run_id, node_key),
        ).fetchall()


def marked_output(control_store: Path, run_id: str, node_key: str) -> list[str]:
    """The output lines the server marked for `node_key` in run `run_id`, in order."""

    with sqlite3.connect(control_store) as control:
        return [
            text
            for (text,) in control.execute(
                "SELECT text FROM sqb_run_output_marks WHERE run_id=? AND node_key=? "
                "ORDER BY node_line",
                (run_id, node_key),
            ).fetchall()
        ]


# Orders, and whether totals was built, in a warehouse `blocked_group_files` built.
ORDER_THROUGH_VIEW_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[targets.development]\nschema = "main"\nconcurrency = 2\n'
    ),
    **{
        f"sql/models/{name}.sql": (
            Path(__file__).resolve().parents[7]
            / f"benchmarks/duckshop/edge_cases/order_through_unselected/sql/models/{name}.sql"
        ).read_text()
        for name in ("order_view", "order_totals")
    },
}

BLOCKED_GROUP_WAREHOUSE: str = (
    "SELECT (SELECT amount FROM orders), "
    "(SELECT count(*) FROM duckdb_tables() WHERE table_name='totals')"
)


def intended_skip_group_files(mode: str) -> dict[str, str]:
    """A group whose feed member holds an asset that skips itself on purpose in `mode`, or with
    mode `targets` is declared only for production while the worker runs on development, then
    loads and models rows behind it beside events; orders and totals members read the gated
    model, and orders also reads events. `all_job` builds every node at once, as one member
    would."""
    gate: str = {
        "targets": (
            "from sqlbuild.assets import asset\n\n\n"
            '@asset(targets=["production"])\n'
            "def gate_feed(ctx):\n"
            '    """A feed that only production has."""\n'
            '    raise AssertionError("gate_feed ran on a target it is not declared for")\n'
        )
    }.get(
        mode,
        "from sqlbuild.assets import asset\n\n\n"
        "@asset\n"
        "def gate_feed(ctx):\n"
        '    """A feed that only production has."""\n'
        f'    return ctx.skip(reason="production only", mode="{mode}")\n',
    )
    project: dict[str, str] = {
        "targets": {
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                '[targets.development]\nschema = "main"\n'
                '[targets.production]\nschema = "prod"\n'
            )
        }
    }.get(mode, {})
    loaders: str = (
        "from python.nodes.assets.gate_feed.asset import gate_feed\n"
        "from sqlbuild.loaders import loader\n\n\n"
        "@loader(write_strategy='replace', depends_on=[gate_feed])\n"
        "def raw_gated(ctx):\n"
        '    """Rows behind the feed."""\n'
        '    return [{"gated_id": 1}]\n\n\n'
        "@loader(write_strategy='replace')\n"
        "def raw_events(ctx):\n"
        '    """Three events."""\n'
        '    return [{"event_id": event_id} for event_id in range(3)]\n'
    )
    return project | {
        "python/nodes/assets/gate_feed/asset.py": gate,
        **node_module_files("python/nodes/loaders/feed.py", loaders),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_gated\n    description: Gated rows.\n    managed: true\n"
            "  - name: raw_events\n    description: Events.\n    managed: true\n"
        ),
        "sql/models/gated.sql": (
            "MODEL (description 'Gated rows.', materialized table);\n"
            'SELECT gated_id FROM __source("raw_gated")\n'
        ),
        "sql/models/events.sql": (
            "MODEL (description 'Events.', materialized table);\n"
            'SELECT event_id FROM __source("raw_events")\n'
        ),
        "sql/models/gated_orders.sql": (
            "MODEL (description 'Orders from gated rows and events.', materialized table);\n"
            'SELECT g.gated_id, e.event_id FROM __ref("gated") AS g '
            'CROSS JOIN __ref("events") AS e\n'
        ),
        "sql/models/event_orders.sql": (
            "MODEL (description 'Orders from events.', materialized table);\n"
            'SELECT event_id FROM __ref("events")\n'
        ),
        "sql/models/gated_totals.sql": (
            "MODEL (description 'Gated totals.', materialized table);\n"
            'SELECT count(*) AS total FROM __ref("gated")\n'
        ),
        "orchestration/jobs/feed_job.toml": (
            'name = "feed_job"\ndescription = "Load the feed and events."\n'
            'select = "+gated +events"\n'
        ),
        "orchestration/jobs/orders_job.toml": (
            'name = "orders_job"\ndescription = "Build orders."\n'
            'select = "gated_orders event_orders"\n'
        ),
        "orchestration/jobs/totals_job.toml": (
            'name = "totals_job"\ndescription = "Build totals."\nselect = "gated_totals"\n'
        ),
        "orchestration/jobs/all_job.toml": (
            'name = "all_job"\ndescription = "Build every node at once."\n'
            'select = "+gated_orders +event_orders +gated_totals"\n'
        ),
        "orchestration/job_groups/annual_orders_job_group.toml": (
            'name = "annual_orders_job_group"\n'
            'description = "Load the feed, then build what reads it."\n'
            'jobs = ["feed_job", "orders_job", "totals_job"]\n'
        ),
    }


def skip_decision_files(
    *,
    view_member: str,
    failing: tuple[str, ...],
    chain_reads: tuple[str, ...] = (),
    present_flag: Path | None = None,
    skip_mode: str = "soft",
) -> dict[str, str]:
    """DuckShop's feed factory as the feed member: one feed of its loop skips itself in
    `skip_mode`, a
    fan-in over both feeds still runs and loads `raw_fan`, and a step and a chain after the skipped
    feed leave `raw_chain` unloaded; views read the two sources, the chain's in `view_member`. The
    feeds in `failing` raise instead. The rounds member's assets read the views, one of them
    both, and load `raw_rounds` back from the fan-in's side; the reports member's asset reads that
    source and a model reads the chain's view. The chain also reads the unmanaged sources in
    `chain_reads`, so with any `raw_chain` loads after the SQL; while `present_flag` exists, the
    absent feed arrives."""
    factory: str = (
        (Path("benchmarks/duckshop/edge_cases/orchestration") / "member_skip_past_built_factory.py")
        .read_text()
        .replace("FAILING: tuple[str, ...] = ()", f"FAILING: tuple[str, ...] = {failing!r}")
        .replace(
            "CHAIN_READS: tuple[str, ...] = ()",
            f"CHAIN_READS: tuple[str, ...] = {chain_reads!r}",
        )
        .replace('PRESENT_FLAG: str = ""', f"PRESENT_FLAG: str = {str(present_flag or '')!r}")
        .replace('SKIP_MODE: str = "soft"', f"SKIP_MODE: str = {skip_mode!r}")
    )
    rounds: str = (
        "from sqlbuild.assets import asset\n"
        "from sqlbuild.loaders import loader\n"
        "from sqlbuild.refs import model\n\n\n"
        '@asset(depends_on=model("fan_view"))\n'
        "def rounds_fan(ctx):\n"
        '    """Reads the fan-in\'s view."""\n'
        "    return ctx.result(materialized=True)\n\n\n"
        '@asset(depends_on=model("chain_view"))\n'
        "def rounds_chain(ctx):\n"
        '    """Reads the chain\'s view."""\n'
        "    return ctx.result(materialized=True)\n\n\n"
        '@asset(depends_on=[model("fan_view"), model("chain_view")])\n'
        "def rounds_both(ctx):\n"
        '    """Reads both views, so one built is enough."""\n'
        "    return ctx.result(materialized=True)\n\n\n"
        "@loader(write_strategy='replace', depends_on=[rounds_fan])\n"
        "def raw_rounds(ctx):\n"
        '    """Rows back from the fan-in\'s side."""\n'
        '    return [{"row_id": 3}]\n'
    )
    chain_view: str = {"rounds_job": " chain_view", "feeds_job": ""}[view_member]
    feeds: str = {"rounds_job": "+fan_view +raw_chain", "feeds_job": "+fan_view +chain_view"}[
        view_member
    ]
    return {
        "sqlbuild_project.toml": (
            'name = "orders"\nadapter = "duckdb"\n'
            '[connections.local]\ndatabase = "warehouse.duckdb"\n'
            '[targets.development]\nschema = "main"\n'
            "[settings]\nallow_warehouse_round_trips = true\n"
        ),
        "python/nodes/feeds/feed_pipeline/factory.py": factory,
        **node_module_files("python/nodes/rounds/nodes.py", rounds),
        "python/nodes/reports/report_rounds/asset.py": (
            "from sqlbuild.assets import asset\n"
            "from sqlbuild.refs import source\n\n\n"
            '@asset(depends_on=source("raw_rounds"))\n'
            "def report_rounds(ctx):\n"
            '    """Reads the rows loaded back."""\n'
            "    return ctx.result(materialized=True)\n"
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_fan\n    description: Fan-in rows.\n    managed: true\n"
            "  - name: raw_chain\n    description: Chain rows.\n    managed: true\n"
            "  - name: raw_rounds\n    description: Rows back.\n    managed: true\n"
            + "".join(
                f"  - name: {name}\n    description: Rows as they arrive.\n" for name in chain_reads
            )
        ),
        "sql/models/fan_view.sql": (
            "MODEL (description 'The fan-in rows.', materialized view);\n"
            'SELECT row_id FROM __source("raw_fan")\n'
        ),
        "sql/models/chain_view.sql": (
            "MODEL (description 'The chain rows.', materialized view);\n"
            'SELECT row_id FROM __source("raw_chain")\n'
        ),
        "sql/models/chain_report.sql": (
            "MODEL (description 'The chain rows reported.', materialized table);\n"
            'SELECT row_id FROM __ref("chain_view")\n'
        ),
        "orchestration/jobs/feeds_job.toml": (
            f'name = "feeds_job"\ndescription = "Run the feeds and their views."\n'
            f'select = "{feeds}"\n'
        ),
        "orchestration/jobs/rounds_job.toml": (
            'name = "rounds_job"\ndescription = "Read the views and load rows back."\n'
            f'select = "rounds_fan rounds_chain rounds_both raw_rounds{chain_view}"\n'
        ),
        "orchestration/jobs/reports_job.toml": (
            'name = "reports_job"\ndescription = "Report the rows loaded back."\n'
            'select = "report_rounds chain_report"\n'
        ),
        "orchestration/job_groups/annual_orders_job_group.toml": (
            'name = "annual_orders_job_group"\n'
            'description = "Run the feeds, read their views, then report."\n'
            'jobs = ["feeds_job", "rounds_job", "reports_job"]\n'
        ),
    }


# Every node the group's members select, as one build's selection.
SKIP_DECISION_SELECTION: str = (
    "+fan_view +chain_view rounds_fan rounds_chain rounds_both raw_rounds report_rounds "
    "chain_report"
)


def one_build_outcomes(
    directory: Path, files: dict[str, str], setup: Callable[[Path], None], selection: str
) -> dict[str, tuple[str, str | None]]:
    """Each node's status and reason, by node key, when one `sqb build` runs `selection` over
    `files` in a fresh copy of the project: a skip's reason, or a failure's first line."""
    write_files(project_dir=directory, files=files)
    setup(directory / "warehouse.duckdb")
    output: Path = directory / "build.json"
    built: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "build",
            "--target",
            "development",
            "--select",
            selection,
            "--json-output",
            str(output),
        ],
        cwd=directory,
        capture_output=True,
        text=True,
        check=False,
    )
    assert output.exists(), built.stdout + built.stderr
    kinds: dict[str, str] = {"view": "model", "table": "model"}
    outcomes: dict[str, tuple[str, str | None]] = {}
    for node in json.loads(output.read_text())["assets"]:
        outcomes[f"{kinds.get(node['kind'], node['kind'])}:{node['name']}"] = (
            node["status"],
            said_why(node.get("skip_reason") or node.get("error_message")),
        )
    return outcomes


# A traceback's last line, the exception's message.
_RAISED: re.Pattern[str] = re.compile(r"Traceback[\s\S]*\n[\w.]+: (?P<said>[^\n]+)\s*")
# Any other reason's first line, without the file it points at.
_FIRST_LINE: re.Pattern[str] = re.compile(r"\s*(?P<said>[^\n]*?)(?: \(File [^\n]*)?(?:\n[\s\S]*)?")


def said_why(reason: str | None) -> str | None:
    """A node's reason as both sides word it: a traceback by its exception's message, else the
    first line without the file it points at."""
    text: str = reason or ""
    said: re.Match[str] | None = _RAISED.fullmatch(text) or _FIRST_LINE.fullmatch(text)
    assert said is not None, text
    return said.group("said") or None


# One build reports no node for an unmanaged source, which a member lists as built.
_UNREPORTED: frozenset[str] = frozenset({"source:raw_orders"})


def group_against_one_build(
    fixtures: tuple[Path, pytest.MonkeyPatch],
    case: tuple[Literal["sqlite", "postgres"], str],
    project: tuple[dict[str, str], Callable[[Path], None]],
) -> tuple[dict[str, tuple[Any, Any]], str, dict[str, str], frozenset[str], str]:
    """One build of the skip-decision selection and the group run of the same `project`, each from
    its own warehouse that `setup` prepares: the nodes whose outcome differs, the group's status,
    each member's status, the nodes one build ran with success, and a report for a failure."""
    tmp_path, monkeypatch = fixtures
    backend, description = case
    files, setup = project
    alone: dict[str, tuple[str, str | None]] = one_build_outcomes(
        tmp_path / "alone", files, setup, SKIP_DECISION_SELECTION
    )
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="SELECT 1",
        expected_status="",
        expected_rows=[],
        default_job_files={},
        queued=("annual_orders_job_group",),
        files=files,
        warehouse_setup=setup,
    )
    with (
        control_database(backend) as url,
        scheduled_worker(tmp_path, monkeypatch, worker_case, database_url=url) as worker,
    ):
        database: str = url or f"sqlite://{worker.control_store}"
        group: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        members: dict[str, str] = dict(
            control_query(
                database,
                "SELECT r.job_key, r.status FROM sqb_runs r WHERE r.parent_run_id=? "
                "AND NOT EXISTS(SELECT 1 FROM sqb_runs s "
                "WHERE s.parent_run_id=r.parent_run_id AND s.rerun_of_run_id=r.run_id)",
                group["run_id"],
            )
        )
        as_members: dict[str, tuple[str, str | None]] = group_node_outcomes(
            database, group["run_id"]
        )
        log: str = worker.log.read_text()
    differences: dict[str, tuple[Any, Any]] = {
        key: (alone.get(key), as_members.get(key))
        for key in filter(
            lambda key: alone.get(key) != as_members.get(key),
            sorted((alone.keys() | as_members.keys()) - _UNREPORTED),
        )
    }
    ran: frozenset[str] = frozenset(filter(lambda key: alone[key][0] == "success", alone))
    report: str = (
        f"(one build, group) per node: {differences}\n"
        f"group {group['status']}: {group.get('status_reason')}\nmembers {members}\n{log}"
    )
    return differences, group["status"], members, ran, report


def group_node_outcomes(database: str, group_run_id: str) -> dict[str, tuple[str, str | None]]:
    """Each node's status and reason, by node key, across a group's latest member attempts, as
    their finish events give them."""
    rows: list[tuple[Any, ...]] = control_query(
        database,
        "SELECT n.node_key, n.status, CAST(e.payload AS TEXT) FROM sqb_run_nodes n "
        "JOIN sqb_runs r ON r.run_id=n.run_id "
        "LEFT JOIN recall_events e ON e.storage_id=n.finished_storage_id "
        "WHERE r.parent_run_id=? AND n.kind='node' AND NOT EXISTS(SELECT 1 FROM sqb_runs s "
        "WHERE s.parent_run_id=r.parent_run_id AND s.rerun_of_run_id=r.run_id)",
        group_run_id,
    )
    outcomes: dict[str, tuple[str, str | None]] = {}
    for key, status, payload in rows:
        change: dict[str, Any] = json.loads(payload or "{}").get("change", {}).get("change", {})
        outcomes[key] = (status, said_why(change.get("error_message")))
    return outcomes


def blocked_group_files(feed: Path, gate: Path) -> dict[str, str]:
    """A group whose marts member reads one node of the staging member, which fails while `feed`
    holds no number, and whose gate member, after marts, waits until the test writes to `gate`."""
    csv: str = "header=true, auto_detect=false"
    return {
        "sql/models/orders.sql": (
            "MODEL (description 'Orders.', materialized table);\n"
            'SELECT amount FROM __ref("stg_orders")\n'
        ),
        "sql/models/stg_orders.sql": (
            "MODEL (description 'Staged orders.', materialized table);\nSELECT 11 AS amount\n"
        ),
        "sql/models/broken_orders.sql": (
            "MODEL (description 'Fed orders.', materialized table);\n"
            "SELECT CAST(value AS INTEGER) AS amount "
            f"FROM read_csv('{feed}', columns={{'value': 'VARCHAR'}}, {csv})\n"
        ),
        "sql/models/totals.sql": (
            "MODEL (description 'Fed totals.', materialized table);\n"
            'SELECT amount FROM __ref("broken_orders")\n'
        ),
        "sql/models/gate_orders.sql": (
            "MODEL (description 'Orders once the test opens the gate.', materialized table);\n"
            'SELECT o.amount FROM __ref("orders") AS o '
            f"CROSS JOIN read_csv('{gate}', columns={{'opened': 'INTEGER'}}, {csv}) AS g\n"
        ),
        "orchestration/jobs/staging_job.toml": (
            'name = "staging_job"\ndescription = "Stage orders."\n'
            'select = "stg_orders broken_orders"\n'
        ),
        "orchestration/jobs/marts_job.toml": (
            'name = "marts_job"\ndescription = "Build marts."\nselect = "orders totals"\n'
        ),
        "orchestration/jobs/gate_job.toml": (
            'name = "gate_job"\ndescription = "Build after marts."\nselect = "gate_orders"\n'
        ),
        "orchestration/job_groups/annual_orders_job_group.toml": (
            'name = "annual_orders_job_group"\n'
            'description = "Stage, build marts, then the gated orders."\n'
            'jobs = ["marts_job", "staging_job", "gate_job"]\n'
        ),
    }


def round_trip_loader_files(
    test_case: BlockedProducerLoadTestCase, description: str
) -> dict[str, str]:
    """DuckShop's blocked-producer loader: marts_job also exports broken_orders through an asset,
    and the case's loader job loads the export back through a loader that depends on the asset;
    each job the case selects for is described `description`."""
    edge_cases: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
    members: list[str] = list(
        dict.fromkeys([test_case.loader_job, "marts_job", "staging_job", "gate_job"])
    )
    return {
        "sqlbuild_project.toml": (
            'name = "orders"\nadapter = "duckdb"\n'
            '[connections.local]\ndatabase = "warehouse.duckdb"\n'
            '[targets.development]\nschema = "main"\n'
            "[settings]\nallow_warehouse_round_trips = true\n"
        ),
        "python/nodes/assets/export_orders/asset.py": (
            edge_cases / "blocked_producer_export.py"
        ).read_text(),
        "python/nodes/loads/raw_exports/loader.py": (
            edge_cases / "blocked_producer_loader.py"
        ).read_text(),
        "sql/sources/raw_exports.yml": (edge_cases / "blocked_producer_loader.yml").read_text(),
        "orchestration/job_groups/annual_orders_job_group.toml": (
            'name = "annual_orders_job_group"\n'
            'description = "Stage, build marts, then the gated orders."\n'
            f"jobs = {json.dumps(members)}\n"
        ),
    } | {
        f"orchestration/jobs/{job}.toml": (
            f'name = "{job}"\ndescription = "{description}"\nselect = "{select}"\n'
        )
        for job, select in test_case.selections.items()
    }


def member_retry_function_files(feed: Path, amount: str) -> dict[str, str]:
    """DuckShop's staging member whose fed orders call functions it never names: broken_orders
    selects `amount`, an expression of the feed's `value`."""
    edge_cases: Path = Path("benchmarks/duckshop/edge_cases/orchestration/member_retry_functions")
    return {
        "orchestration/jobs/staging_job.toml": (edge_cases / "jobs/staging_job.toml").read_text(),
        "sql/functions/sql/order_double.sql": (edge_cases / "order_double.sql").read_text(),
        "sql/functions/sql/order_bonus.sql": (edge_cases / "order_bonus.sql").read_text(),
        "sql/models/broken_orders.sql": (
            "MODEL (description 'Fed orders.', materialized table);\n"
            f"SELECT {amount} AS amount "
            f"FROM read_csv('{feed}', columns={{'value': 'VARCHAR'}}, "
            "header=true, auto_detect=false)\n"
        ),
    }


def loader_member_outcome(
    group: BlockedGroup, loader_job: str, run: dict[str, Any]
) -> tuple[list[str], list[tuple[str, str, str | None]], bool]:
    """What `run`, an attempt of `loader_job`, saw: the members `loader_job` waits for in the
    published group, its nodes as (key, status, the node it was skipped because of), and whether
    the loader's function ran."""
    waits: dict[str, list[str]] = published_member_waits(
        group.database, run["run_id"], "annual_orders_job_group"
    )
    nodes: list[tuple[str, str, str | None]] = [
        (key, status, cause)
        for key, status, cause in control_query(
            group.database,
            "SELECT node_key, status, skipped_because_of FROM sqb_run_nodes "
            "WHERE run_id=? AND kind='node' ORDER BY node_key",
            run["run_id"],
        )
    ]
    return waits[loader_job], nodes, bool(list(group.worker.project.rglob("raw_exports.called")))


def published_member_waits(database: str, run_id: str, group: str) -> dict[str, list[str]]:
    """The members each member of `group` waits for, as the snapshot run `run_id` ran on
    published them."""
    (body,) = control_query(
        database,
        "SELECT d.body FROM sqb_runs r "
        "JOIN sqb_snapshot_documents s ON s.snapshot_id=r.snapshot_id "
        "JOIN sqb_documents d ON d.document_hash=s.document_hash "
        "WHERE r.run_id=? AND s.kind='groups'",
        run_id,
    )[0]
    return json.loads(gzip.decompress(bytes(body)))[group]["jobs"]


_RUN_BLOCKED_SENSOR: str = """\
from sqlbuild.orchestration import PlatformEventKind, RunRequest, platform_event, sensor


@sensor(
    description="Follow each blocked member.",
    when=platform_event(kinds=[PlatformEventKind.RUN_BLOCKED]),
    minimum_interval_seconds=1,
)
def on_run_blocked_sensor(ctx):
    blocked = ctx.event.details
    root = blocked["root_failures"][0]
    key = [blocked["job_key"], root["job_key"], root["node_key"]]
    key.append(str(blocked["upstream_skipped_node_count"]))
    return RunRequest(job="after_root_job", run_key="platform:" + ":".join(key))
"""

_MARTS_ROOT_SENSOR: str = """\
from sqlbuild.orchestration import RunEventKind, RunRequest, run_event, sensor


@sensor(
    description="Follow what held marts back.",
    when=run_event(job="marts_job", kinds=[RunEventKind.BLOCKED]),
    minimum_interval_seconds=1,
)
def on_marts_root_sensor(ctx):
    root = ctx.event.root_failures[0]
    key = [root.job_key, root.node_key, ",".join(root.blocked_jobs)]
    key.append(str(ctx.event.upstream_skipped_node_count))
    key.append(ctx.event.scope.value)
    return RunRequest(job="after_root_job", run_key="run:" + ":".join(key))
"""


def blocked_sensor_files() -> dict[str, str]:
    """Sensors on marts_job's `failed` and `blocked` runs, each requesting its own job, and two that
    name the root failure holding a member back in their run key: one on the `run_blocked` platform
    event, one on marts_job's blocked `RunEvent`."""
    return (
        {
            "orchestration/jobs/after_root_job.toml": (
                'name = "after_root_job"\ndescription = "Follow a root cause."\n'
                'select = "stg_orders"\n'
            ),
            "orchestration/sensors/on_run_blocked_sensor.py": _RUN_BLOCKED_SENSOR,
            "orchestration/sensors/on_marts_root_sensor.py": _MARTS_ROOT_SENSOR,
        }
        | {
            f"orchestration/jobs/after_{kind}_job.toml": (
                f'name = "after_{kind}_job"\ndescription = "Follow a {kind} marts run."\n'
                'select = "stg_orders"\n'
            )
            for kind in ("failed", "blocked")
        }
        | {
            f"orchestration/sensors/on_marts_{kind}_sensor.py": (
                "from sqlbuild.orchestration import RunEventKind, RunRequest, run_event, sensor\n"
                f"@sensor(description='Follow a {kind} marts run.', "
                f"when=run_event(job='marts_job', kinds=[RunEventKind.{kind.upper()}]), "
                "minimum_interval_seconds=1)\n"
                f"def on_marts_{kind}_sensor(ctx):\n    return RunRequest(job='after_{kind}_job')\n"
            )
            for kind in ("failed", "blocked")
        }
    )


def report_totals_files(directory: Path) -> dict[str, str]:
    """A report member after marts: one model reads totals, which marts holds back while staging
    fails, so a retry of staging must resume it through marts; another reads orders and feeds
    gate_orders, so the gate member in `directory` waits for the report member to end."""
    csv: str = "header=true, auto_detect=false"
    return {
        "sql/models/report_totals.sql": (
            "MODEL (description 'Reported totals.', materialized table);\n"
            'SELECT amount FROM __ref("totals")\n'
        ),
        "sql/models/report_orders.sql": (
            "MODEL (description 'Reported orders.', materialized table);\n"
            'SELECT amount FROM __ref("orders")\n'
        ),
        "sql/models/gate_orders.sql": (
            "MODEL (description 'Reported orders once the test opens the gate.', "
            "materialized table);\n"
            'SELECT o.amount FROM __ref("report_orders") AS o '
            f"CROSS JOIN read_csv('{directory / 'gate.fifo'}', columns={{'opened': 'INTEGER'}}, "
            f"{csv}) AS g\n"
        ),
        "orchestration/jobs/report_job.toml": (
            'name = "report_job"\ndescription = "Report totals and orders."\n'
            'select = "report_totals report_orders"\n'
        ),
        "orchestration/job_groups/annual_orders_job_group.toml": (
            'name = "annual_orders_job_group"\n'
            'description = "Stage, build marts and their report, then the gated orders."\n'
            'jobs = ["marts_job", "staging_job", "report_job", "gate_job"]\n'
        ),
    }


@contextmanager
def blocked_member_group(
    directory: Path,
    monkeypatch: pytest.MonkeyPatch,
    backend: str,
    files: dict[str, str],
    files_after_publication: dict[str, str] | None = None,
) -> Iterator[BlockedGroup]:
    """`blocked_group_files` with `files`, and `files_after_publication` written once the location
    published, on a real server and worker, once marts_job ended."""
    feed: Path = directory / "feed.csv"
    _ = feed.write_text("value\ninvalid\n")
    gate: Path = directory / "gate.fifo"
    os.mkfifo(gate)
    case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description="a member held back by another's failure",
        model_sql='SELECT amount FROM __ref("stg_orders")',
        warehouse_query="SELECT 1",
        expected_status="",
        expected_rows=[],
        default_job_files={},
        queued=("annual_orders_job_group",),
        files=blocked_group_files(feed, gate) | files,
        files_after_publication=files_after_publication or {},
    )
    with (
        control_database(backend) as url,
        scheduled_worker(
            directory,
            monkeypatch,
            case,
            server_arguments=("--password-origin", "https://control.example.com"),
            database_url=url,
        ) as worker,
    ):
        database: str = url or f"sqlite://{worker.control_store}"
        marts: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="marts_job"
        )
        group_id: str = str(
            control_query(database, "SELECT run_id FROM sqb_runs WHERE kind='group'")[0][0]
        )
        yield BlockedGroup(worker, database, url, feed, gate, marts, group_id)


def wait_until_gate_read(group: BlockedGroup) -> None:
    """Wait until gate_job reads the gate: it has verified its inputs on the version it was pinned
    to, so the test can change the location's files once its launch is over."""
    deadline: float = time.monotonic() + 30
    while not control_query(
        group.database,
        "SELECT 1 FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id "
        "WHERE r.job_key='gate_job' AND n.node_key='model:gate_orders' AND n.status='running'",
    ):
        assert group.worker.process.poll() is None, group.worker.log.read_text()
        assert time.monotonic() < deadline, group.worker.log.read_text()
        time.sleep(0.05)


def open_gate(gate: Path) -> None:
    """Let the reader of the `gate` pipe go on, without waiting for it to open the pipe."""

    def write() -> None:
        with gate.open("w") as opened:
            _ = opened.write("opened\n1\n")

    threading.Thread(target=write, daemon=True).start()


def started_and_frozen_functions(database: str, run_id: str) -> tuple[list[str], list[str]]:
    """The functions run `run_id`'s build created, and the functions its frozen write set holds,
    from `database`, a control store URL."""
    started: list[tuple[str]] = control_query(
        database,
        "SELECT node_key FROM sqb_run_nodes WHERE run_id=? AND kind='node' "
        "AND started_at IS NOT NULL AND (node_key LIKE ? OR node_key LIKE ?) ORDER BY node_key",
        run_id,
        "udf:%",
        "table_fn:%",
    )
    ((request,),) = control_query(
        database, "SELECT CAST(request_json AS TEXT) FROM sqb_runs WHERE run_id=?", run_id
    )
    frozen: dict[str, Any] = json.loads(request)
    return [key for (key,) in started], sorted(
        fnmatch.filter(frozen["write_set"], "udf:*")
        + fnmatch.filter(frozen["write_set"], "table_fn:*")
    )


def retry_group_member(
    group: BlockedGroup, control: Path, job_key: str, scope: str = "unfinished_nodes"
) -> Any:
    """An admin's retry of `job_key`'s `scope`, such as its unfinished nodes, inside the group run:
    the response."""
    admin: dict[str, Any] = provision_person(
        control, "create-user", "orders-admin", database_url=group.url
    )
    return person_request(
        group.worker.api,
        "/api/control/runs/retry-member",
        body={
            "run_id": str(uuid4()),
            "job_group_run_id": group.group_id,
            "job_key": job_key,
            "scope": scope,
            "reason": "The feed is fixed",
        },
        session=person_login(group.worker.api, admin["name"]),
    )


# The member a case cancels: staging_job mid-statement, or marts_job while it waits for staging.
CANCELLED_MEMBER: dict[str, str] = {"running": "staging_job", "queued": "marts_job"}
# The reason the person gives for cancelling.
MEMBER_CANCEL_REASON: str = "The orders feed is wrong"


# How each kind of member ends once the case's member is cancelled, by (on_failure, stage), and
# each skipped member's status reason, all from a person named orders-admin cancelling it.
STAGING_CANCEL: str = f"staging_job was cancelled by orders-admin: {MEMBER_CANCEL_REASON}"
MARTS_CANCEL: str = f"marts_job was cancelled by orders-admin: {MEMBER_CANCEL_REASON}"
CANCELLED_STAGING: tuple[str, str, list[tuple[str, str, str | None]]] = (
    "staging_job",
    "cancelled",
    [("model:stg_orders", "cancelled", None)],
)
CANCELLED_MARTS: tuple[str, str, list[tuple[str, str, str | None]]] = (
    "marts_job",
    "cancelled",
    [("model:orders", "cancelled", None)],
)
SUCCEEDED_REFUNDS: tuple[str, str, list[tuple[str, str, str | None]]] = (
    "refunds_job",
    "success",
    [("model:refunds", "success", None)],
)
MEMBER_CANCEL_OUTCOMES: dict[
    tuple[str, str],
    tuple[list[tuple[str, str, list[tuple[str, str, str | None]]]], list[tuple[str, str]]],
] = {
    (mode, "running"): (
        [
            ("marts_job", status, [("model:orders", "skipped", "model:stg_orders")]),
            SUCCEEDED_REFUNDS,
            ("report_job", status, [("model:order_report", "skipped", "model:stg_orders")]),
            CANCELLED_STAGING,
        ],
        reasons,
    )
    for mode, status, reasons in (
        ("partial", "blocked", []),
        ("run", "blocked", []),
        (
            "skip",
            "skipped",
            [
                ("marts_job", f"skipped because {STAGING_CANCEL}"),
                ("report_job", f"skipped because {STAGING_CANCEL}"),
            ],
        ),
    )
} | {
    (mode, "queued"): (
        [
            CANCELLED_MARTS,
            SUCCEEDED_REFUNDS,
            ("report_job", status, [("model:order_report", "skipped", "model:orders")]),
            ("staging_job", "success", [("model:stg_orders", "success", None)]),
        ],
        reasons,
    )
    for mode, status, reasons in (
        ("partial", "blocked", []),
        ("run", "blocked", []),
        ("skip", "skipped", [("report_job", f"skipped because {MARTS_CANCEL}")]),
    )
}


def _first_skip(
    member: tuple[str, str, list[tuple[str, str, str | None]]],
) -> tuple[str, str, str | None]:
    """A member's job, then its first skipped node and that node's cause."""
    job: str
    nodes: list[tuple[str, str, str | None]]
    job, _, nodes = member
    key: str
    cause: str | None
    key, _, cause = next(filter(lambda node: node[1] == "skipped", nodes))
    return job, key, cause


def member_cancel_group_reason(
    cancel: str,
    members: list[tuple[str, str, list[tuple[str, str, str | None]]]],
    skip_reasons: list[tuple[str, str]],
) -> str:
    """The group's reason, as a pattern, once `cancel` ended a member: a failed member first, by
    its node and any message, then the cancel, then each member the cancel skipped or blocked, by
    job, naming what held it back as that member's own reason does."""
    said: dict[str, str] = dict(skip_reasons)
    ordered: list[tuple[str, str, list[tuple[str, str, str | None]]]] = sorted(members)
    failed: list[str] = [
        re.escape(f"{job} failed: {nodes[0][0]} ") + ".+"
        for job, _, nodes in filter(lambda member: member[1] == "failed", ordered)
    ]
    held: list[str] = [
        re.escape(f"{job} was skipped: {said[job]}")
        for job, _, _ in filter(lambda member: member[1] == "skipped", ordered)
    ]
    held += [
        re.escape(f"{job} was blocked: {key} was blocked by {cause}, which failed")
        for job, key, cause in map(_first_skip, filter(lambda m: m[1] == "blocked", ordered))
    ]
    held.sort()
    return "; ".join([*failed, re.escape(cancel), *held])


# How each member ends when an admin cancels staging_job mid-statement, every member set to `run`,
# and refunds_job fails on its own.
CANCEL_WITH_FAILED_REFUNDS: list[tuple[str, str, list[tuple[str, str, str | None]]]] = [
    ("marts_job", "blocked", [("model:orders", "skipped", "model:stg_orders")]),
    ("refunds_job", "failed", [("model:refunds", "failed", None)]),
    ("report_job", "blocked", [("model:order_report", "skipped", "model:stg_orders")]),
    CANCELLED_STAGING,
]


def member_cancel_files(
    gate: Path, test_case: MemberCancelTestCase | CancelRetryTestCase
) -> dict[str, str]:
    """A group whose marts member reads staging's stg_orders, whose report member reads marts'
    orders, with an independent refunds member, every member set to the case's `on_failure`.
    staging runs a statement only a cancel ends, or, when the case cancels marts as it waits,
    reads `gate` until the test writes to it."""
    csv: str = "columns={'opened': 'INTEGER'}, header=true, auto_detect=false"
    staging: str = {
        "running": "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
        "queued": f"SELECT opened AS amount FROM read_csv('{gate}', {csv})",
    }[test_case.stage]
    models: dict[str, str] = {
        "stg_orders": staging,
        "orders": 'SELECT amount FROM __ref("stg_orders")',
        "order_report": 'SELECT amount FROM __ref("orders")',
        "refunds": test_case.refunds_sql,
    }
    jobs: dict[str, str] = {
        "staging_job": "stg_orders",
        "marts_job": "orders",
        "report_job": "order_report",
        "refunds_job": "refunds",
    }
    return (
        {
            f"sql/models/{name}.sql": (
                f"MODEL (description 'Model {name}.', materialized table);\n{sql}\n"
            )
            for name, sql in models.items()
        }
        | {
            f"orchestration/jobs/{job}.toml": (
                f'name = "{job}"\ndescription = "Build {select}."\nselect = "{select}"\n'
            )
            for job, select in jobs.items()
        }
        | {
            "orchestration/job_groups/annual_orders_job_group.toml": (
                'name = "annual_orders_job_group"\n'
                'description = "Stage, build marts and the report, and refunds."\n'
                f"jobs = {json.dumps(list(jobs))}\n"
                f'dependencies = {{ on_failure = "{test_case.mode}" }}\n'
            )
        }
    )


@contextmanager
def member_cancel_group(
    directory: Path,
    monkeypatch: pytest.MonkeyPatch,
    test_case: MemberCancelTestCase | CancelRetryTestCase,
) -> Iterator[CancelGroup]:
    """`member_cancel_files` on a real server and worker, with an admin signed in, once
    staging's statement runs."""
    gate: Path = directory / "gate.fifo"
    os.mkfifo(gate)
    case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql='SELECT amount FROM __ref("stg_orders")',
        warehouse_query="SELECT 1",
        expected_status="",
        expected_rows=[],
        default_job_files={},
        queued=("annual_orders_job_group",),
        files=member_cancel_files(gate, test_case),
    )
    with (
        control_database(test_case.backend) as url,
        scheduled_worker(
            directory,
            monkeypatch,
            case,
            server_arguments=("--password-origin", "https://control.example.com"),
            database_url=url,
        ) as worker,
    ):
        database: str = url or f"sqlite://{worker.control_store}"
        admin: dict[str, Any] = provision_person(
            directory / "control", "create-user", "orders-admin", database_url=url
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        deadline: float = time.monotonic() + 30
        while not control_query(
            database,
            "SELECT 1 FROM sqb_run_nodes WHERE node_key='model:stg_orders' AND status='running'",
        ):
            assert worker.process.poll() is None, worker.log.read_text()
            assert time.monotonic() < deadline, worker.log.read_text()
            time.sleep(0.05)
        group_id: str = str(
            control_query(database, "SELECT run_id FROM sqb_runs WHERE kind='group'")[0][0]
        )
        yield CancelGroup(worker, database, url, gate, group_id, session)


def member_cancel_response(group: CancelGroup, job_key: str) -> tuple[int, Any]:
    """A person's cancel of `job_key` inside the group run, as (HTTP status, response body)."""
    request: Request = Request(
        group.worker.api.url + "/api/control/runs/cancel-member",
        data=json.dumps(
            {
                "event_id": str(uuid4()),
                "job_group_run_id": group.group_id,
                "job_key": job_key,
                "reason": MEMBER_CANCEL_REASON,
            }
        ).encode(),
        headers=person_headers(group.session),
    )
    try:
        with urlopen(request, timeout=5) as response:
            return response.status, json.load(response)
    except HTTPError as error:
        return error.code, json.loads(error.read() or b"{}").get("error")


def cancel_member(group: CancelGroup, test_case: MemberCancelTestCase) -> None:
    """Cancel the case's member: through the person API, or with `sqb admin cancel-run` on the
    member's run."""
    job_key: str = CANCELLED_MEMBER[test_case.stage]

    def by_api() -> None:
        assert member_cancel_response(group, job_key) == (200, {"applied": True})

    def by_cli() -> None:
        run_id: str = str(
            control_query(
                group.database,
                "SELECT run_id FROM sqb_runs WHERE parent_run_id=? AND job_key=?",
                group.group_id,
                job_key,
            )[0][0]
        )
        cancelled: subprocess.CompletedProcess[str] = subprocess.run(
            [
                str(Path(sys.executable).with_name("sqb")),
                "admin",
                "--database-env",
                "SQLBUILD_SCHEDULER_TEST_STORE",
                "cancel-run",
                run_id,
                "--event-id",
                str(uuid4()),
                "--reason",
                MEMBER_CANCEL_REASON,
            ],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        assert cancelled.returncode == 0, cancelled.stderr

    {"api": by_api, "cli": by_cli}[test_case.via]()


def retry_cancelled_member(group: CancelGroup, job_key: str) -> Any:
    """The signed-in admin's retry of `job_key`'s unfinished nodes inside the group run: the
    response."""
    return person_request(
        group.worker.api,
        "/api/control/runs/retry-member",
        body={
            "run_id": str(uuid4()),
            "job_group_run_id": group.group_id,
            "job_key": job_key,
            "scope": "unfinished_nodes",
            "reason": "The orders feed is fixed",
        },
        session=group.session,
    )


def member_outcomes(group: CancelGroup) -> list[tuple[str, str, list[tuple[str, str, str | None]]]]:
    """Each member as (job, status, its nodes as (key, status, the node it was skipped because
    of)), by job."""
    rows: list[tuple[Any, ...]] = control_query(
        group.database,
        "SELECT r.job_key, r.status, n.node_key, n.status, n.skipped_because_of FROM sqb_runs r "
        "JOIN sqb_run_nodes n ON n.run_id=r.run_id AND n.kind='node' "
        "WHERE r.parent_run_id=? ORDER BY r.job_key, n.node_key",
        group.group_id,
    )
    members: list[tuple[str, str, list[tuple[str, str, str | None]]]] = []
    for (job, status), nodes in groupby(rows, key=lambda row: (row[0], row[1])):
        members.append((job, status, [(key, node, cause) for _, _, key, node, cause in nodes]))
    return members


def member_cancel_record(group: CancelGroup, job_key: str) -> tuple[str | None, str | None]:
    """Who cancelled `job_key`'s run, by name when a person did, and the reason they gave, as its
    run record reports them."""
    run_id: str = str(
        control_query(
            group.database,
            "SELECT run_id FROM sqb_runs WHERE parent_run_id=? AND job_key=?",
            group.group_id,
            job_key,
        )[0][0]
    )
    run: dict[str, Any] = wait_for_run(
        group.worker.api, group.worker.process, group.worker.log, run_id=run_id
    )
    return run.get("canceller_name") or run.get("cancelled_by"), run.get("cancel_reason")


def skipped_member_reasons(group: CancelGroup) -> list[tuple[str, str]]:
    """Each skipped member's status reason, as (job, reason), by job."""
    return [
        (job, reason)
        for job, reason in control_query(
            group.database,
            "SELECT job_key, status_reason FROM sqb_runs "
            "WHERE parent_run_id=? AND status='skipped' ORDER BY job_key",
            group.group_id,
        )
    ]


def member_attempts(database: str, job_key: str) -> list[tuple[str, bool]]:
    """Each run of `job_key` in order, as (status, whether a person requested it)."""
    return [
        (status, str(requested_by).startswith("principal:"))
        for status, requested_by in control_query(
            database,
            "SELECT status, requested_by FROM sqb_runs WHERE job_key=? ORDER BY queued_at",
            job_key,
        )
    ]


def run_failure_alerts(database: str) -> list[str]:
    """The job of each run that raised a run failure alert, sorted."""
    jobs: dict[str, str] = {
        str(run_id): job_key
        for run_id, job_key in control_query(database, "SELECT run_id, job_key FROM sqb_runs")
    }
    return sorted(
        jobs[str(invocation).removeprefix("platform/")]
        for (invocation,) in control_query(
            database,
            "SELECT invocation_id FROM recall_events WHERE event_type='platform_run_failed'",
        )
    )


def wait_for_sensor_past(group: BlockedGroup, sensor: str, run_id: str) -> None:
    """Wait until `sensor`'s cursor has passed `run_id`'s terminal event."""
    stored: int = control_query(
        group.database, "SELECT last_event_storage_id FROM sqb_runs WHERE run_id=?", run_id
    )[0][0]
    deadline: float = time.monotonic() + 15
    while not any(
        json.loads(cursor)["event_storage_id"] >= stored
        for (cursor,) in control_query(
            group.database,
            "SELECT CAST(s.cursor_json AS TEXT) FROM sqb_trigger_state s "
            "JOIN sqb_triggers t ON t.trigger_id=s.trigger_id "
            "WHERE t.name=? AND s.cursor_json IS NOT NULL",
            sensor,
        )
    ):
        assert time.monotonic() < deadline, group.worker.log.read_text()
        time.sleep(0.05)


def wait_for_sensor_requests(group: BlockedGroup, count: int) -> None:
    """Wait until sensors have requested `count` runs."""
    deadline: float = time.monotonic() + 15
    while len(sensor_requests(group.database)) < count:
        assert time.monotonic() < deadline, group.worker.log.read_text()
        time.sleep(0.05)


def sensor_requests(database: str) -> list[tuple[str, str]]:
    """Each run a sensor requested, as (sensor, run key), sorted."""
    return sorted(
        (str(name), str(run_key))
        for name, run_key in control_query(
            database,
            "SELECT t.name, q.run_key FROM sqb_run_requests q "
            "JOIN sqb_triggers t ON t.trigger_id=q.trigger_id",
        )
    )


def recall_delivery_reports(worker: ScheduledWorker) -> list[dict[str, Any]]:
    """The location's Recall delivery reports, oldest first, from the control store: location
    health leaves them out."""
    rows: list[tuple[Any, ...]] = control_query(
        f"sqlite://{worker.control_store}",
        "SELECT payload FROM recall_events WHERE event_type = 'location_health' "
        "AND json_extract(payload, '$.report.health.kind') = 'recall_delivery' "
        "ORDER BY storage_id",
    )
    return [json.loads(row[0])["report"]["health"] for row in rows]


def wait_for_recall_delivery(
    worker: ScheduledWorker, after: int, wanted: Callable[[dict[str, Any]], bool]
) -> list[dict[str, Any]]:
    """The location's Recall delivery reports, once one past the first `after` is `wanted`."""
    deadline: float = time.monotonic() + 60
    reports: list[dict[str, Any]] = recall_delivery_reports(worker)
    while not any(wanted(report) for report in reports[after:]):
        assert worker.process.poll() is None, worker.log.read_text()
        assert time.monotonic() < deadline, (reports, worker.log.read_text())
        time.sleep(0.5)
        reports = recall_delivery_reports(worker)
    return reports


def recall_delivery_invocations(worker: ScheduledWorker) -> set[str]:
    """The worker invocations of finished runs the server lists for the location to copy."""
    request: Request = Request(
        f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development"
        "/recall-deliveries?since=2000-01-01T00:00:00Z",
        headers={**bearer_headers(worker.api.bearer)},
    )
    with urlopen(request, timeout=5) as response:
        return {row["invocation_id"] for row in json.load(response)}


def target_recall_rows(project: Path, sql: str) -> list[dict[str, Any]]:
    """Rows from the target's own Recall store, through `sqb recall query`."""
    result: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "recall",
            "query",
            "--json",
            "--target",
            "development",
            sql,
        ],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    assert result.returncode == 0, result.stderr
    document: dict[str, Any] = json.loads(result.stdout)
    return [dict(zip(document["columns"], row, strict=True)) for row in document["rows"]]


def target_recall_copies(project: Path, invocations: set[str]) -> dict[str, int]:
    """How many times each invocation is in the target's store."""
    listed: str = ", ".join(repr(invocation) for invocation in sorted(invocations))
    copies: list[dict[str, Any]] = target_recall_rows(
        project,
        "SELECT invocation_id, count(*) AS copies FROM invocations "
        f"WHERE invocation_id IN ({listed}) GROUP BY invocation_id",
    )
    return {row["invocation_id"]: int(row["copies"]) for row in copies}


def target_recall_events(project: Path, invocations: set[str]) -> int:
    """How many events the invocations have in the target's store."""
    listed: str = ", ".join(repr(invocation) for invocation in sorted(invocations))
    events: list[dict[str, Any]] = target_recall_rows(
        project, f"SELECT count(*) AS events FROM events WHERE invocation_id IN ({listed})"
    )
    return int(events[0]["events"])


RECALL_INVOCATION_TABLES: tuple[str, ...] = (
    "recall_invocations",
    "recall_output",
    "recall_events",
    "recall_diagnostics",
    "recall_artifact_refs",
    "recall_heartbeats",
    "recall_delivery",
)


def recall_table_rows(database: Path, invocations: set[str]) -> dict[str, int]:
    """How many rows each Recall table holds for the invocations in a SQLite Recall or control
    store, artifacts counted by the references to them."""
    marks: str = ", ".join("?" for _ in invocations)
    listed: list[str] = sorted(invocations)
    with closing(sqlite3.connect(f"file:{database}?mode=ro", uri=True)) as store:
        counts: dict[str, int] = {
            table: store.execute(
                f"SELECT count(*) FROM {table} WHERE invocation_id IN ({marks})", listed
            ).fetchone()[0]
            for table in RECALL_INVOCATION_TABLES
        }
        counts["recall_artifacts"] = store.execute(
            "SELECT count(*) FROM recall_artifacts WHERE digest IN (SELECT digest "
            f"FROM recall_artifact_refs WHERE invocation_id IN ({marks}))",
            listed,
        ).fetchone()[0]
    return counts


def remove_recall_rows(
    control_store: Path, invocation: str, tables: tuple[str, ...]
) -> dict[str, Any]:
    """Delete the invocation's rows of `tables` from the server's control store, as a worker
    killed before writing them leaves it, and return its header as it was."""
    with closing(sqlite3.connect(control_store, timeout=30)) as store, store:
        store.row_factory = sqlite3.Row
        header: sqlite3.Row = store.execute(
            "SELECT * FROM recall_invocations WHERE invocation_id = ?", (invocation,)
        ).fetchone()
        for table in tables:
            _ = store.execute(f"DELETE FROM {table} WHERE invocation_id = ?", (invocation,))
    return dict(header)


def restore_recall_header(control_store: Path, header: dict[str, Any]) -> None:
    """Write a header back into the server's control store, as a late worker write does."""
    columns: str = ", ".join(f'"{column}"' for column in header)
    marks: str = ", ".join("?" for _ in header)
    with closing(sqlite3.connect(control_store, timeout=30)) as store, store:
        _ = store.execute(
            f"INSERT INTO recall_invocations ({columns}) VALUES ({marks})", tuple(header.values())
        )


def recall_headers(database: Path, invocations: set[str]) -> dict[str, tuple[Any, ...]]:
    """Each invocation's header in a SQLite Recall store: its command, subcommand and whether it
    stands in for one the invocation never recorded."""
    marks: str = ", ".join("?" for _ in invocations)
    with closing(sqlite3.connect(f"file:{database}?mode=ro", uri=True)) as store:
        rows: list[tuple[Any, ...]] = store.execute(
            "SELECT invocation_id, command, subcommand, history_incomplete FROM recall_invocations "
            f"WHERE invocation_id IN ({marks})",
            sorted(invocations),
        ).fetchall()
    return {row[0]: row[1:] for row in rows}


def orphaned_delivery(
    worker: ScheduledWorker, blocked_mode: int, removed: tuple[str, ...] = ("recall_invocations",)
) -> tuple[Path, set[str], str, dict[str, Any], list[dict[str, Any]]]:
    """With the target's store refusing writes until the run ends, delete one worker
    invocation's rows of the `removed` tables on the server, as a worker killed before writing
    them leaves it, then let the store take writes again. Returns the store, the listed
    invocations, the orphan, its header as it was and the delivery reports so far, the last of
    them a refused pass that still counts every listed invocation as missing."""
    store: Path = worker.project.parent / "recall.sqlite3"
    store.chmod(blocked_mode)
    run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
    assert run["status"] == "success", worker.log.read_text()
    listed: set[str] = recall_delivery_invocations(worker)
    orphan: str = sorted(listed)[-1]
    header: dict[str, Any] = remove_recall_rows(worker.control_store, orphan, removed)
    blocked: list[dict[str, Any]] = wait_for_recall_delivery(
        worker, 0, lambda report: report["missing"] == len(listed) and bool(report.get("error"))
    )
    store.chmod(0o644)
    return store, listed, orphan, header, blocked


def recall_view_rows(database: Path, sql: str, invocations: set[str]) -> list[tuple[Any, ...]]:
    """Rows of a Recall view query over the invocations, `?` standing for their list, sorted."""
    marks: str = ", ".join("?" for _ in invocations)
    with closing(sqlite3.connect(f"file:{database}?mode=ro", uri=True)) as store:
        return sorted(store.execute(sql.replace("?", marks), sorted(invocations)).fetchall())


def cost_adapter_source(base: str) -> str:
    """A project adapter named `<base>_costs` that records one resource's cost on every build."""
    module: str = {
        "duckdb": "duckdb.classes.duckdb_adapter",
        "postgres": "postgres.classes.postgres_adapter",
    }[base]
    parent: str = {"duckdb": "DuckDbAdapter", "postgres": "PostgresAdapter"}[base]
    return (
        "from decimal import Decimal\n\n"
        "from sqlbuild._native import ResourceCost\n"
        "from sqlbuild.adapter.contract.classes.resource_costs import ResourceCostsMixin\n"
        f"from sqlbuild.adapters.{module} import {parent}\n"
        "from sqlbuild.cost.models import RunCostSummary\n"
        "from sqlbuild.cost.types import CostCapability, CostStatus\n\n\n"
        f"class CostAdapter(ResourceCostsMixin, {parent}):\n"
        f'    adapter_name = "{base}_costs"\n\n'
        "    def cost_capability(self):\n"
        "        return CostCapability.SNOWFLAKE_QUERY_HISTORY\n\n"
        "    def collect_run_cost(self, **kwargs):\n"
        "        resource = ResourceCost(\n"
        '            resource_type="model", resource_name="orders", warehouse_name="WH",\n'
        '            warehouse_size="Small", warehouse_type="STANDARD", cluster_number=1,\n'
        "            query_count=1, attributed_seconds=Decimal(1), bytes_scanned=1,\n"
        "            estimated_compute_credits=Decimal(1), estimated_usd=Decimal(1),\n"
        "        )\n"
        "        return RunCostSummary(\n"
        "            status=CostStatus.COMPLETE,\n"
        '            usd_per_credit=kwargs["usd_per_credit"],\n'
        '            rate_source=kwargs["rate_source"],\n'
        "            resources=(resource,),\n"
        "        )\n"
    )


def preserve_project_toml(adapter: str, connection_lines: str) -> str:
    """A project whose `development` target is `preserve`, with own tables in `sqlbuild_state`."""
    return (
        f'name = "orders"\nadapter = "{adapter}"\ndefault_target = "development"\n'
        f"[connections.local]\n{connection_lines}"
        '[targets.development]\nschema = "preserve"\ndefault_schema = "sqlbuild_state"\n'
        '[defaults]\nmaterialized = "table"\nschema = "marts"\n'
        "[rules]\nselect = []\n"
    )


@contextmanager
def duckdb_warehouse_connection() -> Iterator[str]:
    """The `[connections.local]` lines of a DuckDB file in the project directory."""
    yield 'database = "warehouse.duckdb"\n'


@contextmanager
def duckdb_attached_warehouse_connection() -> Iterator[str]:
    """The `[connections.local]` lines of a DuckDB file that attaches a second one as `other`."""
    yield (
        'database = "warehouse.duckdb"\n'
        '[[connections.local.attach]]\npath = "other.duckdb"\nalias = "other"\n'
    )


@contextmanager
def postgres_warehouse_connection() -> Iterator[str]:
    """The `[connections.local]` lines of a throwaway PostgreSQL warehouse."""
    with PostgresContainer(POSTGRES_IMAGE, driver=None) as postgres:
        yield (
            f'host = "{postgres.get_container_host_ip()}"\n'
            f"port = {postgres.get_exposed_port(5432)}\n"
            f'dbname = "{postgres.dbname}"\nuser = "{postgres.username}"\n'
            f'password = "{postgres.password}"\n'
        )


def wait_for_mirrored_rows(
    control: Path, table: str, count: int, process: subprocess.Popen[bytes], log: Path
) -> list[dict[str, Any]]:
    """The control store's mirror of a warehouse state table once it holds `count` rows."""
    deadline: float = time.monotonic() + 45
    rows: list[tuple[str]] = []
    while len(rows) < count:
        assert process.poll() is None, log.read_text()
        assert time.monotonic() < deadline, (rows, log.read_text())
        record_finished_run(control)
        time.sleep(0.5)
        with closing(sqlite3.connect(control)) as database:
            rows = database.execute(f"SELECT record_json FROM {table}").fetchall()
    return [json.loads(row) for (row,) in rows]


def stop_before_invocations_rows(warehouse: Path) -> None:
    """Create the target's store with a local compile, then make it refuse invocations rows, as a
    pass killed between a page's other rows and its invocations row leaves it."""
    compiled: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(warehouse.parent),
            "compile",
        ],
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    assert compiled.returncode == 0, compiled.stderr
    with closing(sqlite3.connect(warehouse.parent.parent / "recall.sqlite3")) as writer, writer:
        _ = writer.execute(
            "CREATE TRIGGER stop_before_invocations BEFORE INSERT ON recall_invocations "
            "BEGIN SELECT RAISE(ABORT, 'stopped before the invocations row'); END"
        )


@contextmanager
def restarted_scheduler(group: BlockedGroup) -> Iterator[None]:
    """Stop the group's scheduler, lapse its lease, and start a new one on the same store with the
    same arguments; yields once the new one holds the lease."""
    worker: ScheduledWorker = group.worker
    worker.process.terminate()
    _ = worker.process.wait(timeout=15)
    ((epoch,),) = control_query(
        group.database,
        "UPDATE sqb_scheduler_lease SET expires_at='2000-01-01T00:00:00.000000Z' RETURNING epoch",
    )
    arguments: object = worker.process.args
    assert isinstance(arguments, list), arguments
    with location_process(
        [str(argument) for argument in arguments],
        worker.log,
        worker.log.with_name("scheduler.stdout"),
    ):
        deadline: float = time.monotonic() + 60
        while control_query(group.database, "SELECT epoch FROM sqb_scheduler_lease")[0][0] <= epoch:
            assert time.monotonic() < deadline, worker.log.read_text()
            time.sleep(0.5)
        yield


def version_skip_alerts(group: BlockedGroup) -> list[dict[str, Any]]:
    """The group run's `version_skipped` platform events, oldest first, as alerts receive them."""
    rows: list[tuple[Any, ...]] = control_query(
        group.database,
        "SELECT CAST(payload AS TEXT) FROM recall_events "
        "WHERE event_type='platform_version_skipped' ORDER BY storage_id",
    )
    return [json.loads(row[0])["platform"] for row in rows]


def dag_edges_within(
    project: Path, nodes: set[str], dag_keys: dict[str, str]
) -> set[tuple[str, str]]:
    """`sqb dag`'s edges between `nodes`, its keys renamed by `dag_keys`."""
    result: subprocess.CompletedProcess[str] = run_sqb(project, "--no-color", "dag", "--json")
    assert result.returncode == 0, result.stdout + result.stderr
    edges: set[tuple[str, str]] = {
        (dag_keys.get(edge["from_id"], edge["from_id"]), dag_keys.get(edge["to_id"], edge["to_id"]))
        for edge in json.loads(result.stdout)["edges"]
    }
    return edges & set(itertools.product(nodes, nodes))


def moved_views(fixture_path: str) -> Callable[[Path], None]:
    """A warehouse setup that builds a DuckShop case's models before and after they move, leaving
    one-second old-name views, then runs the case's SQL, leaving the moved models as the project's
    own."""
    return lambda warehouse: _build_moved_views(warehouse, fixture_path)


def _build_moved_views(warehouse: Path, fixture_path: str) -> None:
    fixture: dict[str, Any] = json.loads(Path(fixture_path).read_text())
    project: Path = warehouse.parent
    executable: str = str(Path(sys.executable).with_name("sqb"))
    for models in ("origin_models", "moved_models"):
        for stale in fixture["origin_models"]:
            (project / f"sql/models/{stale}.sql").unlink(missing_ok=True)
        write_files(
            project_dir=project,
            files={f"sql/models/{name}.sql": sql for name, sql in fixture[models].items()},
        )
        built: subprocess.CompletedProcess[str] = subprocess.run(
            [executable, "--project-dir", str(project), "build", "--target", "development"],
            capture_output=True,
            text=True,
            check=False,
        )
        assert built.returncode == 0, built.stdout + built.stderr
    with duckdb.connect(str(warehouse)) as connection:
        _ = connection.execute(fixture["replace_sql"])


SEMANTIC_SHOP_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/semantic_shop")


def semantic_shop_files(orders_sql: str) -> dict[str, str]:
    """The semantic shop's SQL and semantic files, the orders model's body replaced by
    `orders_sql` under its unchanged MODEL header."""

    paths: list[Path] = [
        *SEMANTIC_SHOP_FIXTURE.glob("sql/*/*"),
        *SEMANTIC_SHOP_FIXTURE.glob("semantic/**/*.toml"),
    ]
    files: dict[str, str] = {
        str(path.relative_to(SEMANTIC_SHOP_FIXTURE)): path.read_text() for path in paths
    }
    header: str = files["sql/models/orders.sql"].rsplit(");", 1)[0]
    return files | {"sql/models/orders.sql": f"{header});\n\n{orders_sql}\n"}


# The last model's hook tells the test the run is about to end; its query then runs for seconds
# without needing the control store, so a writer held from then on is held as the run ends.
_LAST_PARCELS_MODEL: str = (
    "MODEL (\n  description 'The last parcels of the run.',\n  materialized table,\n"
    "  pre_hooks [inline_sql(\"COPY (SELECT 1 AS started) TO '{marker}'\")],\n);\n\n"
    "WITH packed AS ({parcels}),\n"
    "  latest AS (SELECT max(parcel) AS parcel FROM packed)\n"
    "SELECT count(*) AS parcels\n"
    "FROM range(100000) AS a CROSS JOIN range(8000) AS b CROSS JOIN latest\n"
    "WHERE (a.range + b.range + latest.parcel) % 7 = 3\n"
)
_PARCEL_MODEL: str = "MODEL (description 'One parcel.', materialized view);\n\nSELECT 1 AS parcel\n"


def ending_at_risk_project(
    project_toml: str, marker: Path
) -> tuple[dict[str, str], dict[str, str]]:
    """The files and job of a run whose worker still has hundreds of events queued as it ends:
    40 parcels packed by a last model that writes `marker` just before its slow query."""
    parcels: str = " UNION ALL ".join(
        f'SELECT parcel FROM __ref("parcel_{index}")' for index in range(40)
    )
    files: dict[str, str] = {
        "sqlbuild_project.toml": project_toml,
        "sql/models/last_parcels.sql": _LAST_PARCELS_MODEL.format(marker=marker, parcels=parcels),
        **{f"sql/models/parcel_{index}.sql": _PARCEL_MODEL for index in range(40)},
    }
    job: dict[str, str] = {
        "orchestration/jobs/annual_orders_job.toml": (
            'name = "annual_orders_job"\ndescription = "Pack the parcels."\n'
            'select = "parcel_* last_parcels"\n[settings]\nconcurrency = 8\n'
        )
    }
    return files, job


def hold_writer_as_run_ends(worker: ScheduledWorker, marker: Path) -> None:
    """Hold the control store's writer from inside the run's last query until the worker gives up
    on Recall, as a slow retention delete holds it, so the worker's last events and its ending
    never reach the server."""
    deadline: float = time.monotonic() + 60
    while not marker.exists():
        assert time.monotonic() < deadline, worker.log.read_text()
        time.sleep(0.02)
    time.sleep(1)
    with closing(sqlite3.connect(worker.control_store, timeout=30, isolation_level=None)) as held:
        _ = held.execute("BEGIN IMMEDIATE")
        while "Recall history for this run is incomplete" not in worker.log.read_text():
            assert time.monotonic() < deadline, worker.log.read_text()
            time.sleep(0.05)
        _ = held.execute("ROLLBACK")


def store_late_endings(control_store: Path, invocations: set[str]) -> None:
    """Store each invocation's own completed ending after its last event, as a worker's ending
    that reaches the server only after its location copied the run."""
    with closing(sqlite3.connect(control_store, timeout=30)) as control:
        control.row_factory = sqlite3.Row
        for invocation in invocations:
            started: sqlite3.Row = control.execute(
                "SELECT * FROM recall_events WHERE invocation_id = ? "
                "AND event_type = 'invocation_started'",
                (invocation,),
            ).fetchone()
            last: int = control.execute(
                "SELECT MAX(invocation_sequence) FROM recall_events WHERE invocation_id = ?",
                (invocation,),
            ).fetchone()[0]
            row: dict[str, Any] = dict(zip(started.keys(), started, strict=True)) | {
                "event_id": f"late-{invocation}",
                "event_type": "invocation_completed",
                "invocation_sequence": last + 1,
            }
            _ = row.pop("storage_id")
            _ = control.execute(
                f"INSERT INTO recall_events ({', '.join(row)}) "
                f"VALUES ({', '.join('?' for _ in row)})",
                tuple(row.values()),
            )
        control.commit()


def store_conflicting_endings(store: Path, invocations: set[str]) -> None:
    """Store in a target store, beside each invocation's reported ending, a cancelled ending of
    the worker's own, after its other events and an hour later, as a worker ending copied after
    the server reported one."""
    with closing(sqlite3.connect(store, timeout=30)) as target:
        target.row_factory = sqlite3.Row
        for invocation in invocations:
            reported: sqlite3.Row = target.execute(
                "SELECT * FROM recall_events WHERE invocation_id = ? AND producer = 'scheduler' "
                "AND event_type IN ('invocation_completed', 'invocation_failed')",
                (invocation,),
            ).fetchone()
            last: int = target.execute(
                "SELECT MAX(invocation_sequence) FROM recall_events WHERE invocation_id = ? "
                "AND producer <> 'scheduler'",
                (invocation,),
            ).fetchone()[0]
            row: dict[str, Any] = dict(zip(reported.keys(), reported, strict=True)) | {
                "event_id": f"conflicting-{invocation}",
                "event_type": "invocation_failed",
                "producer": "sqlbuild",
                "invocation_sequence": last + 1,
                "occurred_at": (datetime.now(UTC) + timedelta(hours=1)).strftime(
                    "%Y-%m-%dT%H:%M:%S.%fZ"
                ),
                "payload": json.dumps({"signal_number": 15}),
            }
            _ = target.execute(
                f"INSERT INTO recall_events ({', '.join(row)}) "
                f"VALUES ({', '.join('?' for _ in row)})",
                tuple(row.values()),
            )
        target.commit()


@contextmanager
def calendar_location(
    test_case: CalendarRefreshTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> Iterator[tuple[SnapshotApi, str, list[str], subprocess.Popen[bytes]]]:
    project: Path = tmp_path / "project"
    data: Path = tmp_path / "fulfillment.json"
    evaluations: Path = tmp_path / "evaluations.jsonl"
    data.write_text(json.dumps({"offsets": [3, 3]}))
    monkeypatch.setenv("SQLBUILD_FULFILLMENT_DATA", str(data))
    monkeypatch.setenv("SQLBUILD_CALENDAR_EVALUATIONS", str(evaluations))
    write_files(
        project_dir=project,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + '\n[connections.local]\ndatabase = "warehouse.duckdb"\n'
            + '\n[targets.development]\nschema = "main"\n'
            + '\n[targets.production]\nschema = "main"\n',
            **{
                path: text.replace("America/New_York", test_case.expected_timezone).replace(
                    'select = "orders"', 'select = "+orders"'
                )
                for path, text in duckshop_orchestration("calendar_orders").items()
            },
            "orchestration/jobs/production_reporting_job.toml": (
                'name = "production_reporting_job"\n'
                'description = "Other target."\n'
                'select = "orders"\n'
                'targets = ["production"]\n'
                'schedule = { calendar = "excluded_calendar", timezone = "UTC" }\n'
            ),
            "orchestration/calendars/excluded_calendar.py": (
                "from sqlbuild.orchestration import calendar\n"
                "@calendar(name='excluded_calendar', description='Other target.', horizon='8s')\n"
                "def excluded_calendar(window):\n"
                "    raise ValueError('excluded calendar must not evaluate')\n"
            ),
            **duckshop_orchestration("platform_orders"),
            "python/providers/fulfillment.py": (
                "import json, os\nfrom pathlib import Path\n"
                "from datetime import timedelta, timezone\n"
                "from sqlbuild.providers import Provider\n"
                "class Fulfillment(Provider):\n"
                '    """Upcoming synthetic fulfillment times."""\n'
                "    def setup(self, ctx):\n        self.record({'phase': 'setup'})\n"
                "    def teardown(self):\n        self.record({'phase': 'teardown'})\n"
                "    def record(self, value):\n"
                "        with Path(os.environ['SQLBUILD_CALENDAR_EVALUATIONS']).open('a') as out:\n"
                "            out.write(json.dumps(value | {'pid': os.getpid()}) + '\\n')\n"
                "    def calendar(self, window):\n"
                "        self.record({'phase': 'evaluate', 'start': window.start.isoformat(), "
                "'end': window.end.isoformat(), 'zone': window.start.tzinfo.key})\n"
                "        data = json.loads(Path(os.environ['SQLBUILD_FULFILLMENT_DATA'])"
                ".read_text())\n"
                "        if data.get('fail'):\n"
                "            raise ValueError('synthetic calendar unavailable')\n"
                "        start = window.start.astimezone(timezone.utc)\n"
                "        return [start + timedelta(seconds=offset) for offset in data['offsets']]\n"
            ),
        },
    )
    with (
        control_database(test_case.backend) as url,
        snapshot_api(tmp_path / "control", database_url=url) as api,
    ):
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        monkeypatch.setenv("SQLBUILD_CONTROL_DATABASE_URL", "unsupported://must-not-open")
        database: str = url or f"sqlite://{tmp_path}/control/.sqlbuild/control.sqlite3"
        monkeypatch.setenv("SQLBUILD_SCHEDULER_TEST_STORE", database)
        config: Path = tmp_path / "scheduler.toml"
        write_server_config(
            config,
            {
                "sandbox_workers": {
                    "local": [
                        {
                            "location": "orders",
                            "target": "development",
                            "server_url": api.url,
                            "slots": 1,
                            "project_dir": str(project),
                            "executable": str(Path(sys.executable).with_name("sqb")),
                        }
                    ]
                }
            },
        )
        arguments: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "serve",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            "development",
        ]
        scheduler_log: Path = tmp_path / "scheduler.log"
        with location_process(
            [
                arguments[0],
                "scheduler",
                "--database-env",
                "SQLBUILD_SCHEDULER_TEST_STORE",
                "--config",
                str(config),
            ],
            scheduler_log,
            tmp_path / "scheduler.stdout",
        ) as scheduler:
            yield api, database, arguments, scheduler


DISCOVERY_NODES: str = '''\
from pathlib import Path

from sqlbuild.assets import AssetContext, asset
from sqlbuild.discovery import Discovered, Item, discover

ITEMS = Path({items!r})


@discover(check_every="60s")
def fulfilment_plan() -> Discovered:
    """Steps of the fulfilment plan."""
    return Discovered(items=[Item(id=step) for step in ITEMS.read_text().split()])


@asset(for_each=fulfilment_plan)
def fulfil(ctx: AssetContext) -> None:
    """Run one step."""
'''


@contextmanager
def restart_calendar(
    test_case: CalendarRefreshTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> Iterator[tuple[SnapshotApi, list[str], dict[str, Any]]]:
    log: Path = tmp_path / "location.log"
    with calendar_location(test_case, tmp_path, monkeypatch) as (
        api,
        database,
        arguments,
        scheduler,
    ):
        with location_process(arguments, log, tmp_path / "first") as process:
            first: dict[str, Any] = wait_for_generation(api, "development", 1, process, log)
        renewal: dict[str, Any] = first["documents"]["calendar_renewals"]["order_reporting_job"]
        missed: datetime = datetime.fromisoformat(renewal["evaluated_through"]) + timedelta(
            seconds=3
        )
        time.sleep(max(0, (missed - datetime.now(UTC)).total_seconds() + 2))
        with location_process(arguments, log, tmp_path / "resumed") as resumed:
            deadline: float = time.monotonic() + 30
            ticks: list[datetime] = []
            while missed not in ticks:
                rows: list[tuple[Any, ...]] = control_query(
                    database, "SELECT scheduled_for FROM sqb_ticks ORDER BY scheduled_for"
                )
                ticks = [datetime.fromisoformat(str(row[0])) for row in rows]
                assert current_snapshot(api, "development")["record"] == first["record"]
                assert (
                    resumed.poll() is None
                    and scheduler.poll() is None
                    and time.monotonic() < deadline
                ), (ticks, log.read_text())
                time.sleep(0.2)
            assert ticks.count(missed) == 1
        yield api, arguments, first
