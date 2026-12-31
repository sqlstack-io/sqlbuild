"""Only a successfully compiled upload may replace an upload target's current snapshot."""

import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    CheckoutPublishTestCase,
    FolderCalendarRenewalTestCase,
    RecoveryUploadTestCase,
    SnapshotApi,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    ControlRelay,
    control_database,
    control_query,
    current_snapshot,
    location_process,
    queue_job_run,
    wait_for_generation,
    wait_for_log,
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

CALENDAR_SCHEDULE: str = 'schedule = { calendar = "delivery_calendar", timezone = "UTC" }\n'


@pytest.mark.parametrize(
    "test_case",
    [
        CheckoutPublishTestCase(
            "a calendar job renews past its horizon on SQLite",
            "development",
            2,
            CALENDAR_SCHEDULE,
            True,
            "sqlite",
        ),
        CheckoutPublishTestCase(
            "a calendar job renews past its horizon on PostgreSQL",
            "development",
            2,
            CALENDAR_SCHEDULE,
            True,
            "postgres",
        ),
        CheckoutPublishTestCase(
            "a cron job on PostgreSQL",
            "development",
            2,
            'schedule = { cron = "0 2 * * *", timezone = "UTC" }\n',
            False,
            "postgres",
        ),
        CheckoutPublishTestCase(
            "an unused calendar on SQLite", "development", 2, "", False, "sqlite"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_upload_target_when_restarting_then_only_valid_uploads_advance_it(  # noqa: PLR0915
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
            "orchestration/jobs/delivery_job.toml": 'name = "delivery_job"\ndescription = "Build orders at delivery times."\nselect = "orders"\n'
            + test_case.schedule,
            "orchestration/calendars/delivery_calendar.py": (
                "from datetime import timedelta\n"
                "from sqlbuild.orchestration import calendar\n"
                "@calendar(name='delivery_calendar', description='Upcoming deliveries.', horizon='8s')\n"
                "def delivery_calendar(window):\n"
                "    return [window.start + timedelta(seconds=3)]\n"
            ),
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
    with control_database(test_case.backend) as database_url:
        control_store: dict[str, str] = {
            True: {},
            False: {"SQLBUILD_CONTROL_DATABASE_URL": str(database_url)},
        }[database_url is None]
        database: str = database_url or f"sqlite://{tmp_path}/.sqlbuild/control.sqlite3"

        def admin(*arguments: str) -> dict[str, Any]:
            return successful(
                administer(installation, list(arguments), extra_environment=control_store)
            )

        _ = admin("create-user", "orders-admin")
        location: str = admin("create-location", "orders")["location_id"]
        token: str = admin(
            "issue-location-token", location, "--expires-at", "2099-01-01T00:00:00Z"
        )["bearer"]
        scope: list[str] = ["--location-id", location, "--target", target]
        key: str = admin("create-service-account", "orders-upload", "--role", "publisher", *scope)[
            "key"
        ]
        location_env: dict[str, str] = environment(
            {"SQLBUILD_LOCATION_TOKEN": token, "HOME": str(tmp_path)}
        )
        with serve(
            installation,
            extra_environment=control_store,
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
            monkeypatch.setenv("SQLBUILD_SCHEDULER_TEST_STORE", database)
            write_server_config(
                scheduler,
                {
                    "sandbox_workers": {
                        "local": [
                            {
                                "location": "orders",
                                "target": target,
                                "server_url": url,
                                "slots": 1,
                                "project_dir": str(folder),
                                "executable": str(binary),
                            }
                        ]
                    }
                },
            )
            # The location starts while the server is unreachable, and waits for it.
            relay: ControlRelay = ControlRelay(url)
            relay.down()
            relayed: list[str] = [*location_args, "serve", "--server", relay.url, *scope]
            with (
                location_process(relayed, log, tmp_path / "stdout", env=location_env) as process,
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

                wait_for_log(process, log, "Waiting for the control server")
                relay.up()
                first: subprocess.CompletedProcess[str] = publish()
                assert first.returncode == 0, first.stderr + log.read_text()
                uploaded: str = wait_for_generation(api, target, 1, process, log)["record"][
                    "snapshot_id"
                ]
                deadline: float = time.monotonic() + 60
                while test_case.renews_calendar and not control_query(
                    database,
                    "SELECT request_id FROM sqb_calendar_results WHERE outcome='renewed' AND snapshot_id=?",
                    uploaded,
                ):
                    assert process.poll() is None and time.monotonic() < deadline, (
                        log.read_text() + scheduler_log.read_text()
                    )
                    time.sleep(0.2)
                run_orders()
                (archive,) = store.rglob("*.tar.zst")
                written: int = archive.stat().st_mtime_ns
                second: subprocess.CompletedProcess[str] = publish("--snapshot", "default")
                assert second.returncode == 0, second.stderr + log.read_text()
                assert archive.stat().st_mtime_ns == written
                _ = wait_for_generation(api, target, test_case.expected_generation, process, log)
                run_orders()
                current: dict[str, object] = current_snapshot(api, target)["record"]
                # A failed poll for uploads leaves the location serving; a refused one stops it.
                pending: str = f"/api/v1/locations/{location}/targets/{target}/snapshots/pending"
                polled: int = relay.paths[pending]
                relay.answer(pending, 500)
                deadline = time.monotonic() + 30
                while relay.paths[pending] < polled + 2:
                    assert process.poll() is None and time.monotonic() < deadline, log.read_text()
                    time.sleep(0.1)
                relay.answer(pending, 401)
                assert process.wait(timeout=30) != 0, log.read_text()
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
            # The live checkout can no longer be prepared, so the restarted location waits for an upload.
            shutil.rmtree(tmp_path / ".sqlbuild/locations" / location)
            for bundle in store.rglob("*.tar.zst"):
                bundle.unlink()
            with location_process(serving, log, tmp_path / "stdout", env=location_env) as restarted:
                wait_for_log(restarted, log, "Retrying in 30 seconds or on the next upload")
                (project / "sql/models/orders.sql").write_text(
                    "MODEL (description 'Fixed orders.');\nSELECT 1 AS order_id\n"
                )
                fixed: subprocess.CompletedProcess[str] = publish()
                assert fixed.returncode == 0, fixed.stderr + log.read_text()
                _ = wait_for_generation(api, target, 3, restarted, log)
        with serve(installation, extra_environment=control_store) as url:
            refused: subprocess.CompletedProcess[str] = publish()
            assert refused.returncode != 0 and f"[targets.{target}]" in refused.stderr, (
                refused.stderr
            )


@pytest.mark.parametrize(
    "test_case",
    [
        FolderCalendarRenewalTestCase(
            "a folder-published calendar on SQLite", "development", 1, "renewed"
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_folder_published_calendar_when_its_target_takes_uploads_then_the_location_renews_it(
    test_case: FolderCalendarRenewalTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    binary: Path = Path(sys.executable).with_name("sqb")
    installation: tuple[Path, Path] = binary, tmp_path
    folder: Path = tmp_path / "folder"
    log: Path = tmp_path / "location.log"
    config: Path = tmp_path / "server.toml"
    config.write_text(
        f'[targets.{test_case.target}]\nartifact_store = "{(tmp_path / "objects").as_uri()}"\n'
    )
    write_files(
        project_dir=folder,
        files={
            "sqlbuild_project.toml": f'name = "orders"\nadapter = "duckdb"\ndefault_target = "{test_case.target}"\n'
            f'[connection]\ndatabase = "orders.db"\n[targets.{test_case.target}]\nschema = "main"\n',
            "sql/models/orders.sql": "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n",
            "orchestration/jobs/delivery_job.toml": 'name = "delivery_job"\ndescription = "Build orders at delivery times."\nselect = "orders"\n'
            + CALENDAR_SCHEDULE,
            "orchestration/calendars/delivery_calendar.py": (
                "from datetime import timedelta\n"
                "from sqlbuild.orchestration import calendar\n"
                "@calendar(name='delivery_calendar', description='Upcoming deliveries.', horizon='8s')\n"
                "def delivery_calendar(window):\n"
                "    return [window.start + timedelta(seconds=3)]\n"
            ),
        },
    )
    location: str = successful(administer(installation, ["create-location", "orders"]))[
        "location_id"
    ]
    token: str = successful(
        administer(
            installation, ["issue-location-token", location, "--expires-at", "2099-01-01T00:00:00Z"]
        )
    )["bearer"]
    location_env: dict[str, str] = environment(
        {"SQLBUILD_LOCATION_TOKEN": token, "HOME": str(tmp_path)}
    )
    location_args: list[str] = [str(binary), "--project-dir", str(folder), "location"]
    scope: list[str] = ["--location-id", location, "--target", test_case.target]
    with serve(installation) as url:
        published: subprocess.CompletedProcess[str] = subprocess.run(
            [
                *location_args,
                "publish",
                "--server",
                url,
                *scope,
                "--generation",
                str(test_case.generation),
            ],
            env=location_env,
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
        assert published.returncode == 0, published.stderr
    database: str = f"sqlite://{tmp_path}/.sqlbuild/control.sqlite3"
    monkeypatch.setenv("SQLBUILD_SCHEDULER_TEST_STORE", database)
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
        snapshot: str = current_snapshot(api, test_case.target)["record"]["snapshot_id"]
        scheduler: Path = tmp_path / "scheduler.toml"
        write_server_config(
            scheduler,
            {
                "sandbox_workers": {
                    "local": [
                        {
                            "location": "orders",
                            "target": test_case.target,
                            "server_url": url,
                            "slots": 1,
                            "project_dir": str(folder),
                            "executable": str(binary),
                        }
                    ]
                }
            },
        )
        with (
            location_process(
                [*location_args, "serve", "--server", url, *scope],
                log,
                tmp_path / "stdout",
                env=location_env,
            ) as process,
            location_process(
                [
                    str(binary),
                    "scheduler",
                    "--database-env",
                    "SQLBUILD_SCHEDULER_TEST_STORE",
                    "--config",
                    str(scheduler),
                ],
                tmp_path / "scheduler.log",
                tmp_path / "scheduler.stdout",
                env=environment({"HOME": str(tmp_path)}),
            ),
        ):
            wait_for_log(process, log, "uploaded checkouts (artifact_store configured)")
            deadline: float = time.monotonic() + 60
            outcomes: set[str] = set()
            while (
                test_case.expected_outcome not in outcomes
                and process.poll() is None
                and time.monotonic() < deadline
            ):
                time.sleep(0.2)
                outcomes = {
                    row[0]
                    for row in control_query(
                        database,
                        "SELECT outcome FROM sqb_calendar_results WHERE snapshot_id=?",
                        snapshot,
                    )
                }
            assert test_case.expected_outcome in outcomes, log.read_text()
            assert current_snapshot(api, test_case.target)["record"]["snapshot_id"] == snapshot


@pytest.mark.parametrize(
    "test_case",
    [
        RecoveryUploadTestCase(
            "an upload committed while its answer is held past the live checkout's retry",
            "development",
            3,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_restarted_location_retrying_its_checkout_when_an_upload_commits_meanwhile_then_it_serves_the_upload(
    test_case: RecoveryUploadTestCase, tmp_path: Path
) -> None:
    binary: Path = Path(sys.executable).with_name("sqb")
    installation: tuple[Path, Path] = binary, tmp_path
    project: Path = tmp_path / "checkout"
    folder: Path = tmp_path / "folder"
    store: Path = tmp_path / "objects"
    log: Path = tmp_path / "location.log"
    target: str = test_case.target
    config: Path = tmp_path / "server.toml"
    config.write_text(f'[targets.{target}]\nartifact_store = "{store.as_uri()}"\n')
    project_file: str = (
        f'name = "orders"\nadapter = "duckdb"\ndefault_target = "{target}"\n'
        f'[connection]\ndatabase = "orders.db"\n[targets.{target}]\nschema = "main"\n'
    )
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": project_file,
            "pyproject.toml": '[project]\nname = "orders"\nversion = "1.0"\nrequires-python = ">=3.12"\n',
            "sql/models/orders.sql": "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n",
        },
    )
    _ = subprocess.run(["uv", "lock", "--offline"], cwd=project, check=True, timeout=30)
    write_files(project_dir=folder, files={"sqlbuild_project.toml": project_file})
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
            installation,
            ["create-service-account", "orders-upload", "--role", "publisher", *scope],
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
        relay: ControlRelay = ControlRelay(url)
        serving: list[str] = [
            *[str(binary), "--project-dir", str(folder), "location", "serve"],
            *["--server", relay.url, *scope],
        ]

        def publish(model: str) -> subprocess.CompletedProcess[str]:
            (project / "sql/models/orders.sql").write_text(model)
            return subprocess.run(
                [str(binary), "publish", "--location-id", location],
                cwd=project,
                env=environment({"SQLBUILD_API_KEY": key, "SQLBUILD_CONTROL_SERVER": url}),
                capture_output=True,
                text=True,
                timeout=60,
                check=False,
            )

        with location_process(serving, log, tmp_path / "stdout", env=location_env) as process:
            first: subprocess.CompletedProcess[str] = publish(
                "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n"
            )
            assert first.returncode == 0, first.stderr + log.read_text()
            live: str = wait_for_generation(api, target, 1, process, log)["record"]["snapshot_id"]
        # The restarted location can't prepare the live checkout until its bundle comes back.
        shutil.rmtree(tmp_path / ".sqlbuild/locations" / location)
        aside: Path = tmp_path / "aside"
        aside.mkdir()
        bundles: dict[Path, Path] = {
            bundle: aside / bundle.name for bundle in store.rglob("*.tar.zst")
        }
        for bundle, held in bundles.items():
            bundle.rename(held)
        with location_process(serving, log, tmp_path / "stdout", env=location_env) as restarted:
            wait_for_log(restarted, log, "Retrying in 30 seconds or on the next upload")
            relay.stall("*/compiled")
            second: subprocess.CompletedProcess[str] = publish(
                "MODEL (description 'Orders.');\nSELECT 2 AS order_id\n"
            )
            assert second.returncode == 0, second.stderr + log.read_text()
            upload: str = current_snapshot(api, target)["record"]["snapshot_id"]
            for bundle, held in bundles.items():
                held.rename(bundle)
            # The live checkout's retry succeeds while the server still holds the upload's answer.
            retried: str = f"Prepared checkout {live} again."
            wait_for_log(restarted, log, retried, timeout=90)
            relay.resume()
            third: subprocess.CompletedProcess[str] = publish(
                "MODEL (description 'Orders.');\nSELECT 3 AS order_id\n"
            )
            assert third.returncode == 0, third.stderr + log.read_text()
            text: str = log.read_text()
            promoted: str = f"Published checkout {upload} as generation 2."
            assert -1 < text.find(retried) < text.find(promoted), text
            assert (
                current_snapshot(api, target)["record"]["generation"]
                == test_case.expected_generation
            ), log.read_text()
