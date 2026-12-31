"""A real Docker location with the installed runtime and an isolated synthetic warehouse."""

import json
import os
import shutil
import socket
import subprocess
import sys
import time
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from http.client import HTTPConnection, HTTPResponse
from http.server import BaseHTTPRequestHandler
from pathlib import Path
from socketserver import UnixStreamServer
from threading import Event, Thread
from typing import Any
from uuid import uuid4

import pytest

import sqlbuild
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    DockerLocation,
    WorkerDeployment,
)

# What the daemon answers for a container that is gone or already being removed.
GONE_CONTAINER_ERRORS: tuple[str, ...] = (
    "No such container",
    "marked for removal",
    "is already in progress",
)
DOCKER_SOCKET: Path = Path(os.environ.get("SQLBUILD_TEST_DOCKER_SOCKET", "/var/run/docker.sock"))
REQUIRES_DOCKER: pytest.MarkDecorator = pytest.mark.skipif(
    os.environ.get("SQLBUILD_REQUIRE_DOCKER_TESTS") != "1"
    and (sys.platform != "linux" or shutil.which("docker") is None or not DOCKER_SOCKET.exists()),
    reason="Docker worker tests require a Linux Docker daemon",
)


def docker_run(socket: Path, *arguments: str) -> subprocess.CompletedProcess[str]:
    """One docker CLI call on `socket`, its output and errors together."""
    return subprocess.run(
        ["docker", "--host", f"unix://{socket}", *arguments],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        timeout=20,
        check=False,
    )


def docker_command(socket: Path, *arguments: str) -> str:
    """Keep daemon errors useful without dumping a container's credential-bearing environment."""
    result: subprocess.CompletedProcess[str] = docker_run(socket, *arguments)
    assert result.returncode == 0, result.stdout
    return result.stdout.strip()


def leftover_container_command(socket: Path, *arguments: str) -> str:
    """`docker_command` on a container the server may be removing as its run ends: the daemon's
    answer also passes when it reports the container gone or being removed."""
    result: subprocess.CompletedProcess[str] = docker_run(socket, *arguments)
    assert result.returncode == 0 or any(
        error in result.stdout for error in GONE_CONTAINER_ERRORS
    ), result.stdout
    return result.stdout.strip()


@contextmanager
def docker_deployment(directory: Path, executable: str) -> Iterator[WorkerDeployment]:
    """The worker inherits only these runtime/project mounts, never the store or daemon socket."""
    socket: Path = DOCKER_SOCKET
    project: Path = directory / "project"
    image: str = os.environ.get("SQLBUILD_TEST_WORKER_IMAGE", "alpine:3.23")
    image_id: str = docker_command(socket, "image", "inspect", "--format", "{{.Id}}", image)
    name: str = f"sqlbuild-test-location-{uuid4()}"
    python: Path = Path(sys.executable)
    installations: list[Path] = [Path(sys.prefix), Path(sys.base_prefix)]
    while python.is_symlink():
        python = python.parent / python.readlink()
        installations.append(python.parent.parent)
    mounts: list[str] = []
    for path in filter(
        Path.exists,
        dict.fromkeys(
            [
                Path("/usr"),
                Path("/lib"),
                Path("/lib64"),
                *installations,
                Path(sqlbuild.__file__).parent.parent,
            ]
        ),
    ):
        mounts.extend(["--volume", f"{path}:{path}:ro"])
    mounts.extend(["--volume", f"{project}:{project}:rw"])
    container: str = docker_command(
        socket,
        "run",
        "--detach",
        "--name",
        name,
        "--network",
        "host",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--memory",
        "768m",
        "--user",
        f"{os.getuid()}:{os.getgid()}",
        "--workdir",
        str(project),
        "--env",
        "HOME=/tmp",
        "--env",
        "SQLBUILD_WORKER_TEST_VALUE=orders-context",
        "--env",
        "SQLBUILD_LOCATION_TOKEN=synthetic-location-credential",
        "--env",
        "SQLBUILD_CONTROL_DATABASE_URL=synthetic-control-store",
        "--env",
        "SQLBUILD_PLATFORM_WEBHOOK_URL=http://127.0.0.1:1/events?token=synthetic-delivery-credential",
        "--env",
        "SQLBUILD_SECURITY_AUDIT_WEBHOOK_URL=http://127.0.0.1:1/audit?token=synthetic-audit-credential",
        "--env",
        "SQLBUILD_SCHEDULER_TEST_STORE=synthetic-configured-store",
        *mounts,
        image_id,
        "/usr/bin/sleep",
        "300",
    )
    try:
        yield WorkerDeployment(
            "docker",
            {"socket": str(socket), "location_container": container, "executable": executable},
            ("--image-id", image_id),
            DockerLocation(image_id, container, socket),
        )
    finally:
        containers: list[str] = docker_command(
            socket, "ps", "--all", "--quiet", "--filter", f"volume={project}"
        ).split()
        for owned in containers:
            _ = (directory / f"docker-{owned}.log").write_text(
                leftover_container_command(socket, "logs", owned)
            )
            _ = leftover_container_command(socket, "rm", "--force", owned)


@contextmanager
def watched_worker_containers(
    location: DockerLocation, location_id: str
) -> Iterator[dict[str, dict[str, Any]]]:
    """Each worker container's latest state, host settings and image while it exists, by name.

    The server may remove a container as soon as its run ends, so read it while it runs.
    """
    seen: dict[str, dict[str, Any]] = {}
    stop: Event = Event()
    shown: str = (
        '{"State":{{json .State}},"HostConfig":{{json .HostConfig}},"Image":{{json .Image}}}'
    )

    def answered(*arguments: str) -> str:
        try:
            return subprocess.run(
                ["docker", "--host", f"unix://{location.socket}", *arguments],
                capture_output=True,
                text=True,
                timeout=20,
                check=True,
            ).stdout
        except (subprocess.TimeoutExpired, subprocess.CalledProcessError):
            return ""

    def inspected(name: str) -> dict[str, dict[str, Any]]:
        try:
            return {name: json.loads(answered("inspect", "--format", shown, name))}
        except json.JSONDecodeError:
            return {}

    def watch() -> None:
        while not stop.is_set():
            listed: str = answered(
                "ps", "--all", "--format", "{{.Names}}", "--filter", f"name=sqlbuild-{location_id}-"
            )
            for name in listed.split():
                seen.update(inspected(name))
            _ = stop.wait(0.02)

    watcher: Thread = Thread(target=watch, daemon=True)
    watcher.start()
    try:
        yield seen
    finally:
        stop.set()
        watcher.join(timeout=30)


def wait_until_removed(location: DockerLocation, name: str, timeout: float = 30) -> None:
    """Wait until the server removed container `name`, allowing for Docker listing an exit late."""
    deadline: float = time.monotonic() + timeout
    while docker_command(location.socket, "ps", "--all", "--quiet", "--filter", f"name={name}"):
        assert time.monotonic() < deadline, f"{name} was never removed"
        time.sleep(0.2)


def wait_until_failed_kept(location: DockerLocation, location_id: str, run_id: str) -> None:
    """Wait until the failed run's container exited with 1; it stays for the failed retention."""
    deadline: float = time.monotonic() + 10
    state: dict[str, object] = worker_container(location, location_id, run_id)
    while state["Running"]:
        assert time.monotonic() < deadline, "Terminal worker did not physically exit"
        time.sleep(0.02)
        state = worker_container(location, location_id, run_id)
    assert state["ExitCode"] == 1


def worker_container(location: DockerLocation, location_id: str, run_id: str) -> dict[str, object]:
    """Return only physical identity/exit evidence, not Docker's secret-bearing configuration."""
    name: str = f"sqlbuild-{location_id}-{run_id}"
    result: dict[str, object] = json.loads(
        docker_command(location.socket, "inspect", "--format", "{{json .State}}", name)
    )
    assert (
        docker_command(location.socket, "inspect", "--format", "{{.Image}}", name)
        == location.image_id
    )
    return result


@contextmanager
def docker_fault_proxy(
    directory: Path,
    upstream: Path,
    answer: Callable[[str, str, int, bytes], tuple[int, bytes]],
    dropping: Event,
) -> Iterator[Path]:
    """Relay Docker API requests to `upstream` with `answer`'s status and body, or close each
    connection unanswered while `dropping` is set."""
    proxy: Path = directory / "docker-proxy.sock"

    class Handler(BaseHTTPRequestHandler):
        def relay(self) -> None:
            connection: HTTPConnection = HTTPConnection("localhost", timeout=5)
            connection.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            connection.sock.settimeout(5)
            connection.sock.connect(str(upstream))
            try:
                body: bytes = self.rfile.read(int(self.headers.get("Content-Length", "0")))
                connection.request(
                    self.command, self.path, body, {"Content-Type": "application/json"}
                )
                response: HTTPResponse = connection.getresponse()
                status, payload = answer(self.command, self.path, response.status, response.read())
                self.send_response(status)
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)
            finally:
                connection.close()

        def drop(self) -> None:
            self.close_connection = True

        def forward(self) -> None:
            {False: self.relay, True: self.drop}[dropping.is_set()]()

        def do_GET(self) -> None:
            self.forward()

        def do_POST(self) -> None:
            self.forward()

        def do_DELETE(self) -> None:
            self.forward()

        def log_message(self, format: str, *args: object) -> None:
            """Never copy credential-bearing Docker requests to test output."""

    with UnixStreamServer(str(proxy), Handler) as server:
        thread: Thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield proxy
        finally:
            server.shutdown()
            thread.join(timeout=6)
            assert not thread.is_alive(), "Docker fault proxy did not stop"
            proxy.unlink(missing_ok=True)


@contextmanager
def lost_start_response(
    directory: Path, upstream: Path, inspection: Event, inspected: list[str]
) -> Iterator[Path]:
    """Fail the real start result and fail inspection of the worker container until `inspection` is
    set; `inspected` collects each inspection of it answered after that."""

    def answer(command: str, path: str, status: int, payload: bytes) -> tuple[int, bytes]:
        started: bool = command == "POST" and path.endswith("/start")
        worker: bool = command == "GET" and path.startswith("/containers/sqlbuild-")
        unavailable: bool = worker and not inspection.is_set()
        assert not started or status == 204, "The actual Docker start must succeed before faulting"
        inspected.extend([path] * (worker and inspection.is_set()))
        return {
            (False, False): (status, payload),
            (True, False): (503, b'{"message":"synthetic lost start response"}'),
            (False, True): (503, b'{"message":"synthetic inspection outage"}'),
        }[(started, unavailable)]

    with docker_fault_proxy(directory, upstream, answer, Event()) as proxy:
        yield proxy


@contextmanager
def unreachable_api(directory: Path, upstream: Path, outage: Event) -> Iterator[Path]:
    """Close every Docker API connection unanswered while `outage` is set, as a restarting Podman
    API service does."""

    def answer(_command: str, _path: str, status: int, payload: bytes) -> tuple[int, bytes]:
        return status, payload

    with docker_fault_proxy(directory, upstream, answer, outage) as proxy:
        yield proxy
