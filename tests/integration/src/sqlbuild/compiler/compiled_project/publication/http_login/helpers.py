"""A plain-HTTP control server, a project that consents per target, and the installed sqb."""

import shutil
import socket
import subprocess
from pathlib import Path
from typing import Any
from urllib.request import HTTPCookieProcessor, build_opener

from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    write_server_config,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.login.helpers import (
    pending_login,
    request,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.wheel.cli.helpers import (
    environment,
)


def free_port() -> int:
    """A port nothing listens on yet."""
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return int(listener.getsockname()[1])


def http_server(
    root: Path, *, allow_http_login: bool, cli_session_minutes: int | None = None
) -> tuple[str, tuple[str, ...]]:
    """A trusted-proxy server on plain HTTP; the test client is the proxy on 127.0.0.1."""
    port: int = free_port()
    origin: str = f"http://127.0.0.1:{port}"
    path: Path = root / "server.toml"
    idle: dict[str, int] = (
        {} if cli_session_minutes is None else {"cli_session_minutes": cli_session_minutes}
    )
    write_server_config(
        path,
        {
            "server": {"allow_http_login": allow_http_login} | idle,
            "trusted_proxy": {
                "origin": origin,
                "trusted_peers": ["127.0.0.1"],
                "identities": {},
            },
        },
    )
    return origin, ("--config", str(path), "--port", str(port))


def client_environment(home: Path) -> dict[str, str]:
    """The client's environment, its sessions saved to a file under `home`.

    CI's session bus keeps its OS credential store locked, so the client goes without one.
    """
    values: dict[str, str] = environment({"HOME": str(home)})
    _ = values.pop("DBUS_SESSION_BUS_ADDRESS", None)
    _ = values.pop("XDG_RUNTIME_DIR", None)
    return values


def sqb(
    arguments: list[str], cwd: Path, home: Path, timeout: int = 30
) -> subprocess.CompletedProcess[str]:
    """The installed sqb run with `arguments` in `cwd`, its saved sessions under `home`."""
    binary: str | None = shutil.which("sqb")
    assert binary is not None
    return subprocess.run(
        [binary, *arguments],
        cwd=cwd,
        env=client_environment(home),
        text=True,
        capture_output=True,
        timeout=timeout,
        check=False,
    )


def sign_in(origin: str, project: Path, home: Path, log: Path) -> int | None:
    """Run `sqb login` over plain HTTP and approve it as the proxy's person."""
    binary: str | None = shutil.which("sqb")
    assert binary is not None
    client: Any = build_opener(HTTPCookieProcessor())
    client.addheaders = [("X-SQB-User", "orders-person")]
    command: list[str] = [binary, "login", "--server", origin, "--allow-http-login", "--no-browser"]
    with pending_login(command, client_environment(home), project, log) as (process, url):
        status, _ = request(
            client,
            f"{origin}/api/auth/cli/approve",
            {"browser_code": url.split("#", 1)[1], "approve": True},
        )
        assert status == 204, f"approval answered HTTP {status}"
        process.communicate(timeout=20)
        return process.returncode


def project_files(project: Path, origin: str, *, allow_http_login: bool) -> None:
    """A DuckDB project served by `origin`; development consents or not, production never."""
    (project / "sql/models").mkdir(parents=True, exist_ok=True)
    _ = (project / "sql/models/orders.sql").write_text(
        "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n"
    )
    _ = (project / "sqlbuild_project.toml").write_text(
        'name = "orders"\nadapter = "duckdb"\ndefault_target = "development"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[targets.development]\nschema = "main"\n'
        f"[targets.development.control]\nallow_http_login = {str(allow_http_login).lower()}\n"
        '[targets.production]\nschema = "production"\n'
        f'[control]\nserver = "{origin}"\nlocation = "orders"\n'
    )
