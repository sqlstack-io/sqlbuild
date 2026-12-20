"""Compare what a separate API client and SQLite reader see, without site packages."""

import json
import os
import sqlite3
import subprocess
import sys
from contextlib import closing
from datetime import datetime
from http.client import HTTPConnection
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Timer
from urllib.parse import urlsplit


def publish(root):
    with subprocess.Popen(
        [sys.argv[1], "dev"], cwd=root, env={}, stdout=subprocess.PIPE, text=True
    ) as server:
        timeout = Timer(30, server.kill)
        timeout.start()
        try:
            url = urlsplit(server.stdout.readline().strip())
            assert url.hostname == "127.0.0.1" and url.port
            with closing(HTTPConnection(url.hostname, url.port, timeout=5)) as client:
                client.request("GET", "/api/snapshot")
                response = client.getresponse()
                assert response.status == 200
                snapshot = json.load(response)
        finally:
            timeout.cancel()
            server.kill()
    assert snapshot["plan"]["order"] == ["orders", "balanced"]
    assert snapshot["job"]["asset"] == "orders"
    due = datetime.fromisoformat(snapshot["schedule"]["next"])
    assert (due.hour, due.minute) == (6, 15)
    return snapshot


with TemporaryDirectory() as directory:
    root = Path(directory)
    fixture = Path(__file__).parent
    (root / "project.py").write_bytes((fixture / "project.py").read_bytes())
    declaration = (fixture / "job.toml").read_text()
    job = root / "job.toml"
    job.write_text(declaration)
    plan = subprocess.check_output([sys.argv[1], "plan"], cwd=root, env={}, timeout=10)
    build = subprocess.check_output(
        [sys.argv[1], "build"], cwd=root, env={"PATH": os.environ["PATH"]}, timeout=10
    )
    assert json.loads(build) == {"orders": 10, "balanced": True}
    first = publish(root)
    assert first["plan"] == json.loads(plan)
    for invalid, message in (
        (declaration.replace('"orders"', '"balanced"'), b"unknown job asset: balanced"),
        (declaration.replace("UTC", "Invalid/Zone"), b"invalid IANA time zone"),
    ):
        job.write_text(invalid)
        rejected = subprocess.run(
            [sys.argv[1], "dev"], cwd=root, env={}, capture_output=True, timeout=10, check=False
        )
        assert rejected.returncode and message in rejected.stderr, rejected.stderr
    job.write_text(declaration.replace("daily_orders", "morning_orders"))
    second = publish(root)
    assert {p.name for p in root.iterdir()} == {"project.py", "job.toml", ".dagnet"}
    with closing(sqlite3.connect(root / ".dagnet" / "control.sqlite3")) as store:
        tables = store.execute("SELECT name FROM sqlite_schema WHERE type = 'table'").fetchall()
        assert tables == [("dgn_snapshots",)], tables
        rows = store.execute("SELECT snapshot FROM dgn_snapshots ORDER BY id")
        assert [json.loads(row[0]) for row in rows] == [first, second]
    print(json.dumps([first["job"]["name"], second["job"]["name"]]))
