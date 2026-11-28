"""Serve DuckShop Scale with `sqb dev` and start a live nightly group run.

python benchmarks/duckshop-scale/serve.py --dir /path/to/duckshop-scale

Generates the project when the directory doesn't exist, starts `sqb dev` on it (the server, the
scheduler and a code location, on loopback and without sign-in), waits for the first publication and
starts `nightly_job_group`. The run builds about 2,900 nodes in 21 member jobs and lasts several
minutes; open the address `sqb dev` prints to watch it. Stop with Ctrl+C.
"""

from __future__ import annotations

import argparse
import http.client
import json
import os
import shutil
import signal
import subprocess
import sys
import time
import uuid
from pathlib import Path

HERE = Path(__file__).resolve().parent
TARGET = "dev"
GROUP = "nightly_job_group"


def main(argv: list[str]) -> int:
    # A supervisor stops the script with SIGTERM; exit through `finally` so `sqb dev` stops too.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--dir", type=Path, required=True, help="the generated project directory")
    parser.add_argument("--port", type=int, default=8000, help="the port sqb dev listens on")
    parser.add_argument(
        "--loader-seconds", default="2", help="how long each loader waits for its API"
    )
    parser.add_argument("--no-run", action="store_true", help="serve without starting a group run")
    parser.add_argument("--sqb", default=shutil.which("sqb") or "sqb", help="the sqb executable")
    arguments = parser.parse_args(argv)

    project = arguments.dir.resolve()
    sqb = str(Path(shutil.which(arguments.sqb) or arguments.sqb).resolve())
    if not project.exists():
        subprocess.run(
            [sys.executable, str(HERE / "generate.py"), "--out", str(project)], check=True
        )
    env = {**os.environ, "DUCKSHOP_SCALE_LOADER_SECONDS": arguments.loader_seconds}
    dev = subprocess.Popen(
        [sqb, "dev", "--plain", "--port", str(arguments.port)], cwd=project, env=env
    )
    try:
        if not arguments.no_run:
            location_id = _wait_for_publication(arguments.port, dev)
            _start_group_run(project, sqb, location_id)
        return dev.wait()
    except KeyboardInterrupt:
        return dev.wait()
    finally:
        if dev.poll() is None:
            dev.terminate()
            dev.wait()


def _dev_store(project: Path) -> str:
    """The store `sqb dev` keeps by default."""
    return str(project / ".sqlbuild" / "control.sqlite3")


def _get(port: int, path: str) -> object:
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=30)
    connection.request("GET", path)
    response = connection.getresponse()
    body = response.read()
    if response.status != 200:
        raise RuntimeError(f"GET {path} answered {response.status}: {body[:300]!r}")
    return json.loads(body)


def _wait_for_publication(port: int, dev: subprocess.Popen[bytes]) -> str:
    """The location's ID, once it has published a snapshot with the nightly group."""
    while dev.poll() is None:
        try:
            for location in _locations(port):
                jobs = _get(port, f"/api/control/locations/{location}/targets/{TARGET}/jobs")
                if GROUP in json.dumps(jobs):
                    return location
        except (OSError, RuntimeError):
            pass
        time.sleep(2)
    raise SystemExit(f"sqb dev stopped with exit status {dev.returncode} before it published")


def _locations(port: int) -> list[str]:
    bootstrap = _get(port, "/api/control/bootstrap")
    assert isinstance(bootstrap, dict)
    return [str(location["location_id"]) for location in bootstrap["access"]["locations"]]


def _start_group_run(project: Path, sqb: str, location_id: str) -> None:
    # `sqb admin` prefers SQLBUILD_CONTROL_DATABASE_URL over the project's store; name the store
    # `sqb dev` keeps so an exported deployment URL is never touched.
    env = {**os.environ, "SQLBUILD_CONTROL_DATABASE_URL": _dev_store(project)}
    result = subprocess.run(
        [
            sqb,
            "admin",
            "request-run",
            location_id,
            GROUP,
            "--target",
            TARGET,
            "--run-id",
            str(uuid.uuid4()),
            "--reason",
            "DuckShop Scale nightly run",
        ],
        cwd=project,
        env=env,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise SystemExit(f"could not start {GROUP}: {result.stderr.strip()}")
    print(result.stderr.strip(), flush=True)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
