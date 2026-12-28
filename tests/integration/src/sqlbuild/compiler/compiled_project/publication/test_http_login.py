"""Installed sign-in over plain HTTP needs the server's and the person's consent, and warns."""

import shutil
import socket
import subprocess
from pathlib import Path
from typing import Any
from urllib.request import HTTPCookieProcessor, build_opener

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    HttpLoginTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    write_server_config,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.login.helpers import (
    pending_login,
    request,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.wheel.cli.helpers import (
    administer,
    environment,
    serve,
    successful,
)

CONSENT_REFUSAL: str = (
    "plain-HTTP sign-in requires allow_http_login = true in [targets.<name>.control]; "
    "outside a project it requires --allow-http-login"
)
SERVER_REFUSAL: str = "this server does not allow plain-HTTP sign-in"
WARNING: str = "plain HTTP exposes your CLI session"


def free_port() -> int:
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return int(listener.getsockname()[1])


def http_server(root: Path, *, allow_http_login: bool) -> tuple[str, tuple[str, ...]]:
    """A trusted-proxy server on plain HTTP; the test client is the proxy on 127.0.0.1."""
    port: int = free_port()
    origin: str = f"http://127.0.0.1:{port}"
    path: Path = root / "server.toml"
    write_server_config(
        path,
        {
            "server": {"allow_http_login": allow_http_login},
            "trusted_proxy": {
                "origin": origin,
                "trusted_peers": ["127.0.0.1"],
                "identities": {},
            },
        },
    )
    return origin, ("--config", str(path), "--port", str(port))


def sqb(
    arguments: list[str], cwd: Path, home: Path, timeout: int = 30
) -> subprocess.CompletedProcess[str]:
    binary: str | None = shutil.which("sqb")
    assert binary is not None
    return subprocess.run(
        [binary, *arguments],
        cwd=cwd,
        env=environment({"HOME": str(home)}),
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
    with pending_login(command, environment({"HOME": str(home)}), project, log) as (process, url):
        status, _ = request(
            client,
            f"{origin}/api/auth/cli/approve",
            {"browser_code": url.split("#", 1)[1], "approve": True},
        )
        assert status == 204, f"approval answered HTTP {status}"
        process.communicate(timeout=20)
        return process.returncode


@pytest.mark.parametrize(
    "test_case",
    [
        HttpLoginTestCase(
            description="neither consents",
            server_allows=False,
            person_consents=False,
            expected_fragment=CONSENT_REFUSAL,
        ),
        HttpLoginTestCase(
            description="only the person consents",
            server_allows=False,
            person_consents=True,
            expected_fragment=SERVER_REFUSAL,
        ),
        HttpLoginTestCase(
            description="only the server consents",
            server_allows=True,
            person_consents=False,
            expected_fragment=CONSENT_REFUSAL,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_plain_http_server_when_either_side_withholds_consent_then_login_is_refused(
    test_case: HttpLoginTestCase,
    tmp_path: Path,
) -> None:
    binary: str | None = shutil.which("sqb")
    assert binary is not None
    home: Path = tmp_path / "person-home"
    home.mkdir()
    origin, arguments = http_server(tmp_path, allow_http_login=test_case.server_allows)
    with serve((Path(binary), tmp_path), authentication_arguments=arguments):
        login: subprocess.CompletedProcess[str] = sqb(
            [
                "login",
                "--server",
                origin,
                "--no-browser",
                *(["--allow-http-login"] if test_case.person_consents else []),
            ],
            tmp_path,
            home,
        )

    assert (login.returncode, test_case.expected_fragment in login.stderr) == (1, True), (
        test_case.description,
        login.stderr,
    )
    assert not (home / ".config/sqlbuild/credentials").exists(), test_case.description


def test_given_both_sides_consent_when_signing_in_over_http_then_session_commands_need_consent_too(
    tmp_path: Path,
) -> None:
    binary: str | None = shutil.which("sqb")
    assert binary is not None
    installation: tuple[Path, Path] = Path(binary), tmp_path
    home: Path = tmp_path / "person-home"
    home.mkdir()
    project: Path = tmp_path / "empty-project"
    project.mkdir()
    origin, arguments = http_server(tmp_path, allow_http_login=True)
    successful(administer(installation, ["create-user", "orders-admin"]))
    location: dict[str, Any] = successful(administer(installation, ["create-location", "orders"]))
    with serve(installation, authentication_arguments=arguments):
        log: Path = tmp_path / "login.log"
        assert sign_in(origin, project, home, log) == 0, log.read_text()
        assert WARNING in log.read_text()
        common: list[str] = [
            "--server",
            origin,
            "--location-id",
            location["location_id"],
            "--target",
            "production",
        ]
        refused: subprocess.CompletedProcess[str] = sqb(["runs", *common], project, home)
        allowed: subprocess.CompletedProcess[str] = sqb(
            ["runs", *common, "--allow-http-login"], project, home
        )

    assert (refused.returncode, CONSENT_REFUSAL in refused.stderr) == (1, True), refused.stderr
    assert (allowed.returncode, WARNING in allowed.stderr) == (0, True), allowed.stderr
