"""Own a disposable packaged PostgreSQL/HTTP/Docker stack without logging credentials."""

from __future__ import annotations

import json
import os
import secrets
import shutil
import subprocess
import time
from collections.abc import Iterator
from contextlib import contextmanager
from datetime import UTC, datetime, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from typing import Any
from uuid import uuid4


class ComposeStack:
    """One test owns its containers, images, PostgreSQL volume, and warehouse volume."""

    def __init__(self, directory: Path) -> None:
        self.directory = directory
        self.name = f"sqlbuild-compose-{uuid4().hex}"
        self.location_id = "00000000-0000-0000-0000-000000000001"
        password: str = secrets.token_hex(24)
        self.environment = os.environ | {
            "COMPOSE_PROJECT_NAME": self.name,
            "SQLBUILD_PORT": "0",
            "DOCKER_GID": str(
                Path(os.environ.get("DOCKER_SOCKET", "/var/run/docker.sock")).stat().st_gid
            ),
            "POSTGRES_PASSWORD": password,
            "SQLBUILD_CONTROL_DATABASE_URL": f"postgresql://sqlbuild:{password}@postgres:5432/sqlbuild",
            "SQLBUILD_SERVER_IMAGE": os.environ.get(
                "SQLBUILD_TEST_SERVER_IMAGE", "sqlbuild-server:test"
            ),
            "SQLBUILD_LOCATION_IMAGE": f"{self.name}:first",
            "SQLBUILD_LOCATION_ID": self.location_id,
            "SQLBUILD_GIT_REVISION": "compose-acceptance",
        }
        self.override = directory / "override.json"
        self.override.write_text(
            json.dumps(
                {"services": {"server": {"extra_hosts": ["host.docker.internal:host-gateway"]}}}
            )
        )
        self.compose_files = [Path("compose.yml").resolve(), self.override]

    def docker(
        self, *arguments: str, check: bool = True, timeout: float = 120
    ) -> subprocess.CompletedProcess[str]:
        started: float = time.monotonic()
        result: subprocess.CompletedProcess[str] = subprocess.run(
            ["docker", *arguments],
            env=self.environment,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        with (self.directory / "commands.jsonl").open("a") as log:
            log.write(
                json.dumps(
                    {
                        "args": arguments,
                        "exit": result.returncode,
                        "seconds": time.monotonic() - started,
                    }
                )
                + "\n"
            )
        assert not check or result.returncode == 0, result.stderr
        return result

    def compose(self, *arguments: str, check: bool = True) -> str:
        configuration: list[str] = []
        for file in self.compose_files:
            configuration.extend(("--file", str(file)))
        return self.docker(
            "compose",
            *configuration,
            *arguments,
            check=check,
        ).stdout.strip()

    def query(self, sql: str) -> list[dict[str, Any]]:
        result: str = self.compose(
            "exec",
            "-T",
            "postgres",
            "psql",
            "-U",
            "sqlbuild",
            "-d",
            "sqlbuild",
            "-At",
            "-c",
            f"SELECT COALESCE(json_agg(result),'[]'::json)::text FROM ({sql}) result",
        )
        return json.loads(result)

    def database_manifest(self) -> dict[str, list[dict[str, Any]]]:
        """Compare persisted rows without exposing credential hashes or payloads in failures."""
        tables: list[dict[str, Any]] = self.query(
            "SELECT tablename,quote_ident(tablename) AS identifier FROM pg_tables "
            "WHERE schemaname='public' ORDER BY tablename"
        )
        return {
            table["tablename"]: self.query(
                "SELECT count(*) AS rows,md5(COALESCE(string_agg(row_to_json(t)::text,"
                "E'\\n' ORDER BY row_to_json(t)::text),'')) AS digest "
                f"FROM public.{table['identifier']} t"
            )
            for table in tables
        }

    def verify_control_store_restore(self, snapshot: dict[str, Any]) -> None:
        """Restore the populated stack into an empty store before allowing either writer back."""
        self.compose("stop", "--timeout", "5", "server")
        manifest: dict[str, list[dict[str, Any]]] = self.database_manifest()
        assert manifest["sqb_runs"][0]["rows"] > 0
        assert manifest["sqb_ticks"][0]["rows"] > 0
        assert manifest["sqb_access_tokens"][0]["rows"] > 0
        self.compose(
            "exec",
            "-T",
            "postgres",
            "pg_dump",
            "-U",
            "sqlbuild",
            "--format=custom",
            "--file=/tmp/control.backup",
            "sqlbuild",
        )
        self.compose("exec", "-T", "postgres", "dropdb", "-U", "sqlbuild", "sqlbuild")
        self.compose("exec", "-T", "postgres", "createdb", "-U", "sqlbuild", "sqlbuild")
        assert self.database_manifest() == {}
        self.compose(
            "exec",
            "-T",
            "postgres",
            "pg_restore",
            "-U",
            "sqlbuild",
            "--exit-on-error",
            "--dbname=sqlbuild",
            "/tmp/control.backup",
        )
        assert self.database_manifest() == manifest
        (self.directory / "restore-manifest.json").write_text(json.dumps(manifest, indent=2))
        self.compose("exec", "-T", "postgres", "rm", "/tmp/control.backup")

        # Retained credentials authenticate the broken location without replacing last-good.
        self.redeploy("broken")
        resumed_at: str = datetime.now(UTC).isoformat()
        self.compose("up", "-d", "--wait", "server")
        self.wait(
            "SELECT event_id FROM recall_events WHERE event_type='location_health' "
            "AND payload->'report'->'health'->>'kind'='compile_failed' "
            f"AND occurred_at>'{resumed_at}'"
        )
        self.wait(
            f"SELECT run_id FROM sqb_runs WHERE origin='schedule' AND queued_at>'{resumed_at}' "
            f"AND snapshot_id='{snapshot['snapshot_id']}' AND status='success'"
        )
        assert (
            self.query(
                "SELECT trigger_id,scheduled_for,count(*) FROM sqb_ticks "
                "GROUP BY trigger_id,scheduled_for HAVING count(*)>1"
            )
            == []
        )
        assert self.query(
            "SELECT image_id,snapshot_id FROM sqb_snapshots "
            "JOIN sqb_current_snapshots USING(snapshot_id,location_id,target)"
        ) == [snapshot]

    def wait(self, sql: str, *, timeout: float = 150) -> list[dict[str, Any]]:
        deadline: float = time.monotonic() + timeout
        rows: list[dict[str, Any]] = self.query(sql)
        while not rows:
            assert time.monotonic() < deadline, f"Timed out: {sql} (logs in {self.directory})"
            time.sleep(0.5)
            rows = self.query(sql)
        with (self.directory / "observations.jsonl").open("a") as log:
            log.write(
                json.dumps({"at": datetime.now(UTC).isoformat(), "query": sql, "rows": rows}) + "\n"
            )
        return rows

    def build_projects(self) -> list[str]:
        cases: dict[str, str] = json.loads(
            Path(
                "benchmarks/duckshop/edge_cases/orchestration/container_deployment.json"
            ).read_text()
        )
        base: str = os.environ.get("SQLBUILD_TEST_LOCATION_IMAGE", "sqlbuild-location:test")
        images: list[str] = []
        for version, sql in cases.items():
            project: Path = self.directory / version
            (project / "sql" / "models").mkdir(parents=True)
            (project / "orchestration/jobs").mkdir(parents=True)
            for relative in ("sqlbuild_project.toml", "orchestration/jobs/refresh_orders_job.toml"):
                shutil.copyfile(Path("deploy/project") / relative, project / relative)
            (project / "sql/models/orders.sql").write_text(
                "MODEL (description 'Example orders.', materialized table);\n" + sql + "\n"
            )
            # Only source enters this build context; credentials stay in the parent process, and
            # the Dockerfile stays beside the project, which may hold only project files.
            dockerfile: Path = self.directory / f"{version}.Dockerfile"
            dockerfile.write_text(
                f"FROM {base}\nENV SQLBUILD_GIT_REVISION={version}\n"
                "COPY --chown=10001:10001 . /project/\n"
            )
            self.docker(
                "build", "--file", str(dockerfile), "--tag", f"{self.name}:{version}", str(project)
            )
            # A location installs each uploaded checkout's locked dependencies with uv.
            assert (
                "uv "
                in self.docker(
                    "run", "--rm", "--entrypoint", "uv", f"{self.name}:{version}", "--version"
                ).stdout
            ), "a project image built on the runtime stage keeps uv"
            images.append(
                self.docker(
                    "image", "inspect", "--format", "{{.Id}}", f"{self.name}:{version}"
                ).stdout.strip()
            )
        return images

    def register(self) -> None:
        self.compose("up", "-d", "--wait", "postgres")
        location: dict[str, Any] = json.loads(
            self.compose(
                "run",
                "--rm",
                "--no-deps",
                "server",
                "admin",
                "create-location",
                "orders",
                "--json",
            )
        )
        self.location_id = location["location_id"]
        self.environment["SQLBUILD_LOCATION_ID"] = self.location_id
        expiry: str = (datetime.now(UTC) + timedelta(hours=1)).isoformat()
        bearer: str = self.compose(
            "run",
            "--rm",
            "--no-deps",
            "-T",
            "server",
            "admin",
            "issue-location-token",
            self.location_id,
            "--expires-at",
            expiry,
        )
        self.environment["SQLBUILD_LOCATION_TOKEN"] = bearer.strip()

    def wait_removed(self, container: str, timeout: float = 60) -> None:
        """Wait until the server removed `container`; the engine may list an exit late."""
        deadline: float = time.monotonic() + timeout
        while self.docker("ps", "--all", "--quiet", "--filter", f"name={container}").stdout.strip():
            assert time.monotonic() < deadline, f"{container} was never removed"
            time.sleep(0.5)

    def redeploy(self, version: str) -> None:
        self.environment["SQLBUILD_LOCATION_IMAGE"] = f"{self.name}:{version}"
        self.compose("up", "-d", "--no-deps", "location")

    def close(self) -> None:
        self.compose("stop", "--timeout", "5", "server", "location", check=False)
        for service in ("server", "location", "postgres"):
            (self.directory / f"{service}.log").write_text(
                self.compose("logs", "--no-color", service, check=False)
            )
        workers: list[str] = self.docker(
            "ps", "--all", "--quiet", "--filter", f"name=sqlbuild-{self.location_id}-"
        ).stdout.split()
        for worker in workers:
            output: subprocess.CompletedProcess[str] = self.docker(
                "logs", "--timestamps", worker, check=False
            )
            (self.directory / f"worker-{worker}.log").write_text(output.stdout + output.stderr)
            self.docker("rm", "--force", worker)
        self.compose("down", "--volumes", "--remove-orphans")
        for version in ("first", "second", "broken"):
            self.docker("image", "rm", f"{self.name}:{version}", check=False)


@contextmanager
def platform_receiver() -> Iterator[tuple[int, list[dict[str, Any]], dict[str, datetime]]]:
    """Own the real webhook HTTP boundary even if stack cleanup itself fails.

    Yields the port, the delivered events, and when each event ID was first received.
    """
    events: list[dict[str, Any]] = []
    received_at: dict[str, datetime] = {}

    class Receiver(BaseHTTPRequestHandler):
        def do_POST(self) -> None:
            event: dict[str, Any] = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            assert self.headers["Idempotency-Key"] == event["event_id"]
            received_at.setdefault(event["event_id"], datetime.now(UTC))
            events.append(event)
            self.send_response(204)
            self.end_headers()

        def log_message(self, format: str, *args: object) -> None:
            """Keep HTTP chatter out of test output."""

    with ThreadingHTTPServer(("0.0.0.0", 0), Receiver) as receiver:
        thread: Thread = Thread(target=receiver.serve_forever, daemon=True)
        thread.start()
        try:
            yield receiver.server_port, events, received_at
        finally:
            receiver.shutdown()
            thread.join(timeout=5)
            assert not thread.is_alive()


# The server's liveness timings, fixed in sqlbuild-orchestration and documented in
# website/src/content/docs/docs/cli/server.mdx; the compose stack does not override them.
# A location is broken once it has been silent for over LOCATION_SILENCE_SECONDS.
LOCATION_SILENCE_SECONDS: float = 90
# The maintenance loop sleeps this long between health scans, after scanning and retention.
WATCHDOG_SCAN_SECONDS: float = 30
# The platform webhook polls for new events this often, and gives up on a request after
# WEBHOOK_REQUEST_SECONDS, retrying the same event on the next poll.
WEBHOOK_POLL_SECONDS: float = 5
WEBHOOK_REQUEST_SECONDS: float = 10
# `sqb location serve` reports its health, which refreshes last_seen_at, this often.
LOCATION_REPORT_SECONDS: float = 30


def location_check_in_deadline_seconds() -> float:
    """The longest a running location can take to check in again.

    The next report is due within one report interval. A report that fails or overruns its tick
    is skipped, so one further interval is allowed as slack.
    """
    return 2 * LOCATION_REPORT_SECONDS


def wait_for_location_check_in(stack: ComposeStack, *, since: str) -> str:
    """Wait until the location has reported after `since`, a control-store timestamp.

    An outage is reported once per last_seen_at. If the location has not checked in since the
    server restarted, stopping it repeats an outage the watchdog may already have reported
    while the server was down, and no fresh `location_broken` event is sent.
    """
    timeout: float = location_check_in_deadline_seconds()
    deadline: float = time.monotonic() + timeout
    sql: str = (
        "SELECT MAX(last_seen_at) AS last_seen_at FROM sqb_location_instances "
        f"WHERE location_id='{stack.location_id}'"
    )
    while True:
        fresh: list[dict[str, Any]] = stack.query(
            f"{sql} HAVING MAX(last_seen_at)>'{since}'::timestamptz"
        )
        if fresh:
            return fresh[0]["last_seen_at"]
        if time.monotonic() >= deadline:
            latest: list[dict[str, Any]] = stack.query(sql)
            raise AssertionError(
                f"Location {stack.location_id} did not check in within {timeout:.0f}s after "
                f"the server restarted at {since}; its latest check-in is "
                f"{latest[0]['last_seen_at'] if latest else 'missing'} "
                f"(logs in {stack.directory})"
            )
        time.sleep(0.5)


def location_outage_deadline_seconds() -> float:
    """The longest a stopped location's outage can take to reach the webhook receiver.

    The location last reported no later than the stop, so it is silent for long enough
    LOCATION_SILENCE_SECONDS after it. The next scan follows within one scan interval, and a
    loaded runner can stretch a scan cycle by as much again. Delivery takes one webhook poll and
    request, and one retry of both is allowed.
    """
    return (
        LOCATION_SILENCE_SECONDS
        + 2 * WATCHDOG_SCAN_SECONDS
        + 2 * (WEBHOOK_POLL_SECONDS + WEBHOOK_REQUEST_SECONDS)
    )


def stop_location_after_check_in(
    stack: ComposeStack, events: list[dict[str, Any]], *, since: str
) -> tuple[set[str], datetime]:
    """Stop the location once it has checked in after `since`, so the stop starts a fresh outage.

    Returns the IDs of the platform events received before the stop, and when it was stopped.
    """
    wait_for_location_check_in(stack, since=since)
    prior_events: set[str] = {event["event_id"] for event in events}
    stack.compose("stop", "--timeout", "1", "location")
    return prior_events, datetime.now(UTC)


def wait_for_location_outage(
    events: list[dict[str, Any]],
    prior_events: set[str],
    received_at: dict[str, datetime],
    *,
    location_id: str,
    stopped_at: datetime,
) -> dict[str, Any]:
    """Wait for fresh delivery, not an outage already received during a prior restart."""
    timeout: float = location_outage_deadline_seconds()
    deadline: float = time.monotonic() + timeout
    matches: list[dict[str, Any]] = []
    while not matches:
        if time.monotonic() >= deadline:
            raise AssertionError(
                _location_outage_failure(
                    events,
                    prior_events,
                    received_at,
                    location_id=location_id,
                    stopped_at=stopped_at,
                    timeout=timeout,
                )
            )
        time.sleep(0.5)
        matches = list(
            filter(
                lambda event: (
                    event["event_id"] not in prior_events
                    and event["payload"]["platform"]["kind"] == "location_broken"
                ),
                events,
            )
        )
    return matches[0]


def _location_outage_failure(
    events: list[dict[str, Any]],
    prior_events: set[str],
    received_at: dict[str, datetime],
    *,
    location_id: str,
    stopped_at: datetime,
    timeout: float,
) -> str:
    """Describe what the receiver heard after the stop, and any earlier outage of the location."""

    def received(event: dict[str, Any]) -> str:
        at: datetime | None = received_at.get(event["event_id"])
        if at is None:
            return "unknown"
        return f"{(at - stopped_at).total_seconds():+.1f}s"

    after_stop: list[str] = [
        f"{event['payload']['platform'].get('kind')} at {received(event)}"
        for event in events
        if event["event_id"] not in prior_events
    ]
    earlier_outages: list[str] = [
        f"last_seen_at {event['payload']['platform'].get('last_seen_at')} "
        f"received {received(event)}"
        for event in events
        if event["event_id"] in prior_events
        and event["payload"]["platform"].get("kind") == "location_broken"
        and event["payload"]["platform"].get("location_id") == location_id
    ]
    return (
        "Native platform sink did not report the stopped location within "
        f"{timeout:.0f}s of the stop at {stopped_at.isoformat()}. "
        f"Events received after the stop (relative to it): {after_stop or 'none'}. "
        "Outages of this location received before the stop, which suppress a repeat with "
        f"the same last_seen_at: {earlier_outages or 'none'}."
    )
