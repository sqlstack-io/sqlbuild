"""Only a successfully compiled upload may replace an upload target's current snapshot."""

import subprocess
import sys
from pathlib import Path

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    CheckoutPublishTestCase,
    SnapshotApi,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    current_snapshot,
    location_process,
    queue_job_run,
    wait_for_generation,
    wait_for_run,
    write_server_config,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.wheel.cli.helpers import (
    administer,
    environment,
    serve,
    successful,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        CheckoutPublishTestCase(
            "two uploads survive a restart and a broken checkout", "development", 2
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_upload_target_when_restarting_then_only_valid_uploads_advance_it(
    test_case: CheckoutPublishTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    binary: Path = Path(sys.executable).with_name("sqb")
    installation: tuple[Path, Path] = binary, tmp_path
    project: Path = tmp_path / "checkout"
    folder: Path = tmp_path / "folder"
    target: str = test_case.target
    log: Path = tmp_path / "location.log"
    store: Path = tmp_path / "objects"
    config: Path = tmp_path / "server.toml"
    config.write_text(f'[targets.{target}]\nartifact_store = "{store.as_uri()}"\n')
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": f'name = "orders"\nadapter = "duckdb"\ndefault_target = "{target}"\n'
            f'env_file = ".env"\n[connection]\ndatabase = "orders.db"\n[targets.{target}]\nschema = "main"\n',
            "pyproject.toml": '[project]\nname = "orders"\nversion = "1.0"\nrequires-python = ">=3.12"\n',
            "sql/models/orders.sql": "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n",
            "orchestration/jobs/orders_job.toml": 'name = "orders_job"\ndescription = "Build orders."\nselect = "orders"\n',
            ".env": "SQLBUILD_CONTROL_SERVER=http://invalid.example.com\n",
        },
    )
    _ = subprocess.run(["uv", "lock", "--offline"], cwd=project, check=True, timeout=30)
    write_files(
        project_dir=folder,
        files={
            "sqlbuild_project.toml": (project / "sqlbuild_project.toml").read_text(),
            ".env": "",
            "sql/models/local.sql": "MODEL (description 'Local.');\nSELECT 2 AS local_id\n",
        },
    )
    successful(administer(installation, ["create-user", "orders-admin"]))
    location: str = successful(administer(installation, ["create-location", "orders"]))[
        "location_id"
    ]
    token: str = successful(
        administer(
            installation, ["issue-location-token", location, "--expires-at", "2099-01-01T00:00:00Z"]
        )
    )["bearer"]
    scope: list[str] = ["--location-id", location, "--target", target]
    key: str = successful(
        administer(
            installation, ["create-service-account", "orders-upload", "--role", "publisher", *scope]
        )
    )["key"]
    location_env: dict[str, str] = environment(
        {"SQLBUILD_LOCATION_TOKEN": token, "HOME": str(tmp_path)}
    )
    with serve(
        installation,
        authentication_arguments=(
            "--config",
            str(config),
            "--password-origin",
            "https://control.example.com",
        ),
    ) as url:
        api: SnapshotApi = SnapshotApi(url=url, location_id=location, bearer=token)
        location_args: list[str] = [str(binary), "--project-dir", str(folder), "location"]
        endpoint: list[str] = ["--server", url, *scope]
        serving: list[str] = [*location_args, "serve", *endpoint]

        def publish(*extra: str) -> subprocess.CompletedProcess[str]:
            return subprocess.run(
                [str(binary), "publish", "--location-id", location, *extra],
                cwd=project,
                env=environment({"SQLBUILD_API_KEY": key, "SQLBUILD_CONTROL_SERVER": url}),
                capture_output=True,
                text=True,
                timeout=60,
                check=False,
            )

        named: subprocess.CompletedProcess[str] = publish("--snapshot", "preview")
        assert named.returncode != 0 and "--snapshot default" in named.stderr, named.stderr
        scheduler: Path = tmp_path / "scheduler.toml"
        scheduler_log: Path = tmp_path / "scheduler.log"
        monkeypatch.setenv(
            "SQLBUILD_SCHEDULER_TEST_STORE", f"sqlite://{tmp_path}/.sqlbuild/control.sqlite3"
        )
        write_server_config(
            scheduler,
            {
                "launchers": {
                    "local": [
                        {
                            "location": "orders",
                            "target": target,
                            "server_url": url,
                            "max_workers": 1,
                            "project_dir": str(folder),
                            "executable": str(binary),
                        }
                    ]
                }
            },
        )
        with (
            location_process(serving, log, tmp_path / "stdout", env=location_env) as process,
            location_process(
                [
                    str(binary),
                    "scheduler",
                    "--database-env",
                    "SQLBUILD_SCHEDULER_TEST_STORE",
                    "--config",
                    str(scheduler),
                ],
                scheduler_log,
                tmp_path / "scheduler.stdout",
                env=environment({"HOME": str(tmp_path)}),
            ) as worker,
        ):

            def run_orders() -> None:
                run_id: str = queue_job_run(location, "orders_job")
                run: dict[str, object] = wait_for_run(api, worker, scheduler_log, run_id=run_id)
                assert run["status"] == "success", (run, scheduler_log.read_text())
                assert (folder / "orders.db").is_file()
                with duckdb.connect(str(folder / "orders.db"), read_only=True) as warehouse:
                    assert warehouse.execute("SELECT order_id FROM orders").fetchall() == [(1,)]

            first: subprocess.CompletedProcess[str] = publish()
            assert first.returncode == 0, first.stderr + log.read_text()
            _ = wait_for_generation(api, target, 1, process, log)
            run_orders()
            (archive,) = store.rglob("*.tar.zst")
            written: int = archive.stat().st_mtime_ns
            second: subprocess.CompletedProcess[str] = publish("--snapshot", "default")
            assert second.returncode == 0, second.stderr + log.read_text()
            assert archive.stat().st_mtime_ns == written
            _ = wait_for_generation(api, target, test_case.expected_generation, process, log)
            run_orders()
            current: dict[str, object] = current_snapshot(api, target)["record"]
        (folder / "sql/models/local.sql").write_text(
            "MODEL (description 'Local.');\nSELECT 3 AS local_id\n"
        )
        with location_process(serving, log, tmp_path / "stdout", env=location_env):
            (project / "sql/models/orders.sql").write_text(
                "MODEL (description 'Orders.'); SELECT FROM"
            )
            broken: subprocess.CompletedProcess[str] = publish()
            assert broken.returncode != 0 and "Waiting for the location" in broken.stderr, (
                broken.stderr
            )
            direct: subprocess.CompletedProcess[str] = subprocess.run(
                [*location_args, "publish", *endpoint, "--generation", "3"],
                env=location_env,
                capture_output=True,
                text=True,
                timeout=30,
                check=False,
            )
            assert direct.returncode != 0 and "sqb publish" in direct.stderr, direct.stderr
            assert current_snapshot(api, target)["record"] == current, log.read_text()
    with serve(installation) as url:
        refused: subprocess.CompletedProcess[str] = publish()
        assert refused.returncode != 0 and f"[targets.{target}]" in refused.stderr, refused.stderr
