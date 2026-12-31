"""A project role that grants `snapshot.publish` on one target lets a person approve uploads there only."""

import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    PublishRoleTestCase,
    SnapshotApi,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    control_database,
    current_snapshot,
    free_port,
    location_process,
    wait_for_generation,
    write_server_config,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    proxy_request,
    publication_code,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.wheel.cli.helpers import (
    administer,
    environment,
    serve,
    successful,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

PROJECT_FILE: str = (
    'name = "orders"\nadapter = "duckdb"\ndefault_target = "development"\n'
    '[connection]\ndatabase = "orders.db"\n'
    '[targets.development]\nschema = "main"\n[targets.production]\nschema = "main"\n'
)
# The test server answers on plain HTTP, so the checkout's targets consent to signing in over it.
CHECKOUT_FILE: str = PROJECT_FILE + (
    "[targets.development.control]\nallow_http_login = true\n"
    "[targets.production.control]\nallow_http_login = true\n"
)
ROLES_FILE: str = (
    '[roles.development_publisher]\ndescription = "Publish development checkouts"\n\n'
    '[[roles.development_publisher.grants]]\nnodes = ["sql/models"]\n'
    'permissions = ["snapshot.publish"]\n'
)
DECISION: str = "/api/auth/cli/publication/decision"
REFUSAL: str = "missing snapshot.publish permission for this target; granted by roles: admin"
KEY_REFUSAL: str = "Publication failed: API rejected the request with HTTP 403 Forbidden"


@pytest.mark.parametrize(
    "test_case",
    [
        PublishRoleTestCase("on SQLite", "sqlite", REFUSAL, KEY_REFUSAL),
        PublishRoleTestCase("on PostgreSQL", "postgres", REFUSAL, KEY_REFUSAL),
    ],
    ids=lambda case: case.description,
)
def test_given_a_role_granting_publish_on_development_when_a_person_approves_then_only_development_takes_the_upload(  # noqa: PLR0915
    test_case: PublishRoleTestCase, tmp_path: Path
) -> None:
    binary: Path = Path(sys.executable).with_name("sqb")
    installation: tuple[Path, Path] = binary, tmp_path
    project: Path = tmp_path / "checkout"
    folder: Path = tmp_path / "folder"
    store: Path = tmp_path / "objects"
    config: Path = tmp_path / "server.toml"
    port: int = free_port()
    url: str = f"http://127.0.0.1:{port}"
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": CHECKOUT_FILE,
            "pyproject.toml": '[project]\nname = "orders"\nversion = "1.0"\nrequires-python = ">=3.12"\n',
            "sql/models/orders.sql": "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n",
            "roles.toml": ROLES_FILE,
        },
    )
    _ = subprocess.run(["uv", "lock", "--offline"], cwd=project, check=True, timeout=30)
    write_files(project_dir=folder, files={"sqlbuild_project.toml": PROJECT_FILE, ".env": ""})
    with control_database(test_case.backend) as database_url:
        control_store: dict[str, str] = {
            True: {},
            False: {"SQLBUILD_CONTROL_DATABASE_URL": str(database_url)},
        }[database_url is None]

        def admin(*arguments: str) -> dict[str, Any]:
            return successful(
                administer(installation, list(arguments), extra_environment=control_store)
            )

        owner: dict[str, Any] = admin("create-user", "orders-admin")
        developer: dict[str, Any] = admin("create-principal", "orders-developer")
        # People reach a plain-HTTP server through a trusted proxy, which names them per request.
        write_server_config(
            config,
            {
                "server": {"allow_http_login": True},
                "trusted_proxy": {
                    "origin": url,
                    "trusted_peers": ["127.0.0.1"],
                    "identities": {
                        "orders-admin": owner["principal_id"],
                        "orders-developer": developer["principal_id"],
                    },
                },
                "targets": {
                    "development": {"artifact_store": store.as_uri()},
                    "production": {"artifact_store": store.as_uri()},
                },
            },
        )
        location: str = admin("create-location", "orders")["location_id"]
        token: str = admin(
            "issue-location-token", location, "--expires-at", "2099-01-01T00:00:00Z"
        )["bearer"]
        keys: dict[str, str] = {
            target: admin(
                "create-service-account",
                f"orders-{target}-upload",
                "--role",
                "publisher",
                "--location-id",
                location,
                "--target",
                target,
            )["key"]
            for target in ("development", "production")
        }
        location_env: dict[str, str] = environment(
            {"SQLBUILD_LOCATION_TOKEN": token, "HOME": str(tmp_path)}
        )
        with serve(
            installation,
            extra_environment=control_store,
            authentication_arguments=("--config", str(config), "--port", str(port)),
        ):
            api: SnapshotApi = SnapshotApi(url=url, location_id=location, bearer=token)

            def serving(target: str) -> list[str]:
                return [
                    str(binary),
                    "--project-dir",
                    str(folder),
                    "location",
                    "serve",
                    "--server",
                    url,
                    "--location-id",
                    location,
                    "--target",
                    target,
                ]

            def publish(target: str, key: str) -> subprocess.CompletedProcess[str]:
                return subprocess.run(
                    [str(binary), "publish", "--location-id", location, "--target", target],
                    cwd=project,
                    env=environment({"SQLBUILD_API_KEY": key, "SQLBUILD_CONTROL_SERVER": url}),
                    capture_output=True,
                    text=True,
                    timeout=60,
                    check=False,
                )

            def approval(target: str, log: Path) -> subprocess.Popen[bytes]:
                with log.open("ab") as output:
                    return subprocess.Popen(
                        [
                            str(binary),
                            "publish",
                            "--location-id",
                            location,
                            "--target",
                            target,
                            "--no-browser",
                        ],
                        cwd=project,
                        env=environment({"SQLBUILD_CONTROL_SERVER": url, "HOME": str(tmp_path)}),
                        stdout=output,
                        stderr=output,
                    )

            development_log: Path = tmp_path / "development.log"
            production_log: Path = tmp_path / "production.log"
            with (
                location_process(
                    serving("development"),
                    development_log,
                    tmp_path / "development.stdout",
                    env=location_env,
                ) as development,
                location_process(
                    serving("production"),
                    production_log,
                    tmp_path / "production.stdout",
                    env=location_env,
                ) as production,
            ):
                first: subprocess.CompletedProcess[str] = publish(
                    "development", keys["development"]
                )
                assert first.returncode == 0, first.stderr + development_log.read_text()
                _ = wait_for_generation(api, "development", 1, development, development_log)
                released: subprocess.CompletedProcess[str] = publish(
                    "production", keys["production"]
                )
                assert released.returncode == 0, released.stderr + production_log.read_text()
                _ = wait_for_generation(api, "production", 1, production, production_log)
                # A publisher key covers the one target it was created for.
                crossed: subprocess.CompletedProcess[str] = publish(
                    "production", keys["development"]
                )
                assert crossed.returncode != 0, crossed.stderr
                assert test_case.expected_key_refusal in crossed.stderr, crossed.stderr
                assigned: tuple[int, str] = proxy_request(
                    url,
                    "orders-admin",
                    "/api/admin/roles",
                    {
                        "principal_id": developer["principal_id"],
                        "role": "development_publisher",
                        "location_id": location,
                        "target": "development",
                    },
                )
                assert assigned == (200, '{"applied":true}')
                write_files(
                    project_dir=project,
                    files={
                        "sql/models/orders.sql": "MODEL (description 'Orders.');\nSELECT 2 AS order_id\n"
                    },
                )
                approved_log: Path = tmp_path / "approved.log"
                approved: subprocess.Popen[bytes] = approval("development", approved_log)
                code: str = publication_code(approved, approved_log)
                assert proxy_request(url, "orders-developer", DECISION, [code, True]) == (204, "")
                assert approved.wait(timeout=60) == 0, approved_log.read_text()
                _ = wait_for_generation(api, "development", 2, development, development_log)
                refused_log: Path = tmp_path / "refused.log"
                refused: subprocess.Popen[bytes] = approval("production", refused_log)
                code = publication_code(refused, refused_log)
                assert proxy_request(url, "orders-developer", DECISION, [code, True]) == (
                    403,
                    test_case.expected_refusal,
                )
                refused.kill()
                _ = refused.wait(timeout=30)
                assert current_snapshot(api, "production")["record"]["generation"] == 1
