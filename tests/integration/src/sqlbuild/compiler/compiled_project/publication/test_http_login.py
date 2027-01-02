"""Installed sign-in over plain HTTP needs the server's and the person's consent, and warns."""

import shutil
import subprocess
import uuid
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    CliIdleTestCase,
    HttpConsentTestCase,
    HttpLoginTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    control_database,
    control_query,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.http_login.helpers import (
    http_server,
    project_files,
    sign_in,
    sqb,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.wheel.cli.helpers import (
    administer,
    serve,
    successful,
)

CONSENT_REFUSAL: str = (
    "plain-HTTP sign-in requires allow_http_login = true in [targets.<name>.control]; "
    "outside a project it requires --allow-http-login"
)
SERVER_REFUSAL: str = "this server does not allow plain-HTTP sign-in"
WARNING: str = "plain HTTP exposes your CLI session"


@pytest.mark.parametrize(
    "test_case",
    [
        HttpLoginTestCase(
            description="neither consents",
            server_allows=False,
            login_flags=(),
            expected_fragment=CONSENT_REFUSAL,
        ),
        HttpLoginTestCase(
            description="only the person consents",
            server_allows=False,
            login_flags=("--allow-http-login",),
            expected_fragment=SERVER_REFUSAL,
        ),
        HttpLoginTestCase(
            description="only the server consents",
            server_allows=True,
            login_flags=(),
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
            ["login", "--server", origin, "--no-browser", *test_case.login_flags],
            tmp_path,
            home,
        )

    assert (login.returncode, test_case.expected_fragment in login.stderr) == (1, True), (
        test_case.description,
        login.stderr,
    )
    assert not (home / ".config/sqlbuild/credentials").exists(), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        HttpConsentTestCase(
            description="a person signed in over plain HTTP",
            expected_anonymous_refusal="the server reads runs only with credentials",
            expected_consent_refusal=CONSENT_REFUSAL,
            expected_warning=WARNING,
            expected_signed_in_answers=(
                "in this location and target",
                "missing view.sql permission for this target",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_both_sides_consent_when_signing_in_over_http_then_each_command_needs_its_own_consent(
    test_case: HttpConsentTestCase,
    tmp_path: Path,
) -> None:
    binary: str | None = shutil.which("sqb")
    assert binary is not None
    installation: tuple[Path, Path] = Path(binary), tmp_path
    home: Path = tmp_path / "person-home"
    home.mkdir()
    outside: Path = tmp_path / "empty-project"
    outside.mkdir()
    project: Path = tmp_path / "orders"
    project.mkdir()
    origin, arguments = http_server(tmp_path, allow_http_login=True)
    successful(administer(installation, ["create-user", "orders-admin"]))
    location: dict[str, Any] = successful(administer(installation, ["create-location", "orders"]))
    with serve(installation, authentication_arguments=arguments):
        log: Path = tmp_path / "login.log"
        assert sign_in(origin, outside, home, log) == 0, log.read_text()
        assert test_case.expected_warning in log.read_text()
        reads: list[str] = [
            "runs",
            "--server",
            origin,
            "--location-id",
            location["location_id"],
            "--target",
            "development",
        ]
        runs_refused: subprocess.CompletedProcess[str] = sqb(reads, outside, home)
        runs_allowed: subprocess.CompletedProcess[str] = sqb(
            [*reads, "--allow-http-login"], outside, home
        )
        project_files(project, origin, allow_http_login=False)
        runs_flag_in_project: subprocess.CompletedProcess[str] = sqb(
            [*reads, "--allow-http-login"], project, home
        )
        login_with_flag_only: subprocess.CompletedProcess[str] = sqb(
            ["login", "--server", origin, "--allow-http-login", "--no-browser"], project, home
        )
        sync_refused: subprocess.CompletedProcess[str] = sqb(
            ["--no-color", "build"], project, home, timeout=120
        )
        selector: list[str] = [
            "--no-color",
            "build",
            "--server",
            origin,
            "--location-id",
            location["location_id"],
            "--select",
            f"failed:{uuid.uuid4()}",
        ]
        control: list[str] = ["control", "sql", "model:orders", *reads[1:]]
        project_refusals: list[subprocess.CompletedProcess[str]] = [
            sqb(selector, project, home, timeout=120),
            sqb([*control, "--allow-http-login"], project, home),
        ]
        project_files(project, origin, allow_http_login=True)
        runs_setting_only: subprocess.CompletedProcess[str] = sqb(reads, project, home)
        sync_allowed: subprocess.CompletedProcess[str] = sqb(
            ["--no-color", "build"], project, home, timeout=120
        )
        project_sessions: list[subprocess.CompletedProcess[str]] = [
            sqb(selector, project, home, timeout=120),
            sqb(control, project, home),
        ]
        runs_other_target: subprocess.CompletedProcess[str] = sqb(
            [*reads[:-1], "production"], project, home
        )
        _ = (project / "sqlbuild_local.toml").write_text('target = "production"\n')
        login_local_target: subprocess.CompletedProcess[str] = sqb(
            ["login", "--server", origin, "--no-browser"], project, home
        )
        _ = (project / "sqlbuild_local.toml").write_text('target = "missing"\n')
        logout_https: subprocess.CompletedProcess[str] = sqb(
            ["logout", "--server", "https://127.0.0.1:9"], project, home
        )

    # Over HTTPS the target plays no part, so a project that names an unknown one still signs out.
    assert (logout_https.returncode, "unknown target" in logout_https.stderr) == (0, False), (
        logout_https.stderr
    )
    # Without consent, here or for another target, a read sends no credentials and the server refuses it.
    for anonymous in (runs_refused, runs_flag_in_project, runs_other_target):
        assert (
            anonymous.returncode,
            test_case.expected_anonymous_refusal in anonymous.stderr,
            test_case.expected_warning in anonymous.stderr,
        ) == (1, True, False), anonymous.stderr
    # Inside a project only the target's setting consents: the flag alone is refused before any request.
    for refused in project_refusals:
        assert (
            refused.returncode != 0,
            test_case.expected_consent_refusal in refused.stderr,
        ) == (True, True), refused.stderr
    # The target's setting consents, so the server answers the signed-in person: no such run, and no role to read SQL.
    for session, answer in zip(project_sessions, test_case.expected_signed_in_answers, strict=True):
        assert (
            test_case.expected_warning in session.stderr,
            answer in session.stderr,
            test_case.expected_consent_refusal in session.stderr,
        ) == (True, True, False), session.stderr
    for signed_in in (runs_allowed, runs_setting_only):
        assert (signed_in.returncode, test_case.expected_warning in signed_in.stderr) == (
            0,
            True,
        ), signed_in.stderr
    # Sign-in reads the consent of the target sqlbuild_local.toml selects, like every other command.
    for login_refused in (login_with_flag_only, login_local_target):
        assert (
            login_refused.returncode,
            test_case.expected_consent_refusal in login_refused.stderr,
        ) == (1, True), login_refused.stderr
    assert (
        sync_refused.returncode,
        f"Warehouse sync skipped: {test_case.expected_consent_refusal}" in sync_refused.stderr,
    ) == (0, True), sync_refused.stderr
    assert (
        sync_allowed.returncode,
        f"{test_case.expected_warning} to anyone who can read network traffic.\nWarehouse sync"
        in sync_allowed.stderr,
        test_case.expected_consent_refusal in sync_allowed.stderr,
    ) == (0, True, False), sync_allowed.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        CliIdleTestCase("five idle minutes on SQLite", "sqlite", (("cli_session_minutes", 5),), 5),
        CliIdleTestCase(
            "five idle minutes on PostgreSQL", "postgres", (("cli_session_minutes", 5),), 5
        ),
        CliIdleTestCase("the plain-HTTP default without the setting", "sqlite", (), 15),
    ],
    ids=lambda case: case.description,
)
def test_given_cli_session_minutes_when_a_person_signs_in_then_the_session_idles_out_after_them(
    test_case: CliIdleTestCase,
    tmp_path: Path,
) -> None:
    binary: str | None = shutil.which("sqb")
    assert binary is not None
    installation: tuple[Path, Path] = Path(binary), tmp_path
    home: Path = tmp_path / "person-home"
    home.mkdir()
    outside: Path = tmp_path / "empty-project"
    outside.mkdir()
    origin, arguments = http_server(
        tmp_path, allow_http_login=True, server_settings=test_case.server_settings
    )
    with control_database(test_case.backend) as url:
        store: dict[str, str] = {True: {}, False: {"SQLBUILD_CONTROL_DATABASE_URL": str(url)}}[
            url is None
        ]
        database: str = url or f"sqlite://{tmp_path / '.sqlbuild/control.sqlite3'}"
        successful(
            administer(installation, ["create-user", "orders-admin"], extra_environment=store)
        )
        location: dict[str, Any] = successful(
            administer(installation, ["create-location", "orders"], extra_environment=store)
        )
        reads: list[str] = [
            "runs",
            "--server",
            origin,
            "--location-id",
            location["location_id"],
            "--target",
            "development",
            "--allow-http-login",
        ]
        with serve(installation, extra_environment=store, authentication_arguments=arguments):
            log: Path = tmp_path / "login.log"
            assert sign_in(origin, outside, home, log) == 0, log.read_text()
            stored: list[tuple[Any, ...]] = control_query(
                database, "SELECT cli_idle_minutes FROM sqb_sessions"
            )
            signed_in: subprocess.CompletedProcess[str] = sqb(reads, outside, home)
            expired: list[tuple[Any, ...]] = control_query(
                database, "UPDATE sqb_sessions SET expires_at = created_at RETURNING session_id"
            )
            idled_out: subprocess.CompletedProcess[str] = sqb(reads, outside, home)

    assert (stored, len(expired)) == ([(test_case.expected_idle_minutes,)], 1), (
        test_case.description
    )
    assert signed_in.returncode == 0, signed_in.stderr
    # Past its idle time the server no longer accepts the session, so the read asks for a new sign-in.
    assert (
        idled_out.returncode,
        "CLI session is unavailable or revoked; run sqb login again" in idled_out.stderr,
    ) == (1, True), idled_out.stderr
