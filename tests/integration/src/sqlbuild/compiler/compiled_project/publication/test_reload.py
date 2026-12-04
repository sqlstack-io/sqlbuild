"""A native supervisor reloads real project interpreters through the authenticated HTTP API."""

import json
import os
import signal
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path
from typing import Any

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import PUBLISHABLE_FILES
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    LocationDatabaseTestCase,
    LocationRecallStoreTestCase,
    LocationReloadTestCase,
    LocationShutdownTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    current_snapshot,
    location_process,
    published_connection_health,
    snapshot_api,
    wait_for_generation,
    wait_for_interpreter,
    wait_for_location_health,
    wait_for_log,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        LocationReloadTestCase(
            "healthy connection",
            "development",
            7,
            int(sys.platform == "win32"),
            "warehouse.duckdb",
            True,
        ),
        LocationReloadTestCase(
            "failed connection with encoded target",
            "preview #1",
            7,
            int(sys.platform == "win32"),
            "missing/warehouse.duckdb",
            False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_served_location_when_inputs_change_or_restart_then_generations_reload_without_losing_last_good(  # noqa: PLR0915
    test_case: LocationReloadTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project: Path = tmp_path / "project"
    compiler_pid: Path = tmp_path / "compiler.pid"
    calendar: str = "orchestration/calendars/compiler_probe_calendar.py"
    orchestration: dict[str, str] = {
        calendar: (
            "from sqlbuild.orchestration import calendar\n"
            "import os\nfrom pathlib import Path\n"
            f"Path({str(compiler_pid)!r}).write_text(str(os.getpid()))\n"
            'print("Orders declaration loaded.")\n'
            "@calendar(name='compiler_probe_calendar', description='Probe.', horizon='1d')\n"
            "def compiler_probe(window):\n    return []\n"
        ),
        "orchestration/jobs/daily_orders_job.toml": (
            'name = "daily_orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
        ),
    }
    files: dict[str, str] = PUBLISHABLE_FILES | {
        "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
        + f"\n[connections.local]\ndatabase = {json.dumps(test_case.database)}\n"
        + f'\n[targets.{json.dumps(test_case.target)}]\nschema = "main"\n',
        **orchestration,
        "python/event_sinks/orders.py": 'print("Loading orders sink", flush=True)\n',
    }
    write_files(project_dir=project, files=files)
    _ = subprocess.run(["git", "init", "-q", str(project)], check=True, capture_output=True)
    monkeypatch.setenv("SQLBUILD_CONTROL_DATABASE_URL", "unsupported://must-not-open")
    with snapshot_api(tmp_path / "control") as api:
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        # A presentation-only width fallback must not bypass the native-only supervisor.
        # Keep the adversarial width out of pytest's own terminal reporter.
        environment: dict[str, str] = os.environ | {"COLUMNS": "999999999999999999999999999999"}
        arguments: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "serve",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            test_case.target,
        ]
        log: Path = tmp_path / "location.log"
        publications: Path = tmp_path / "publications.jsonl"
        with location_process(arguments, log, publications, env=environment) as process:
            first: dict[str, Any] = wait_for_generation(api, test_case.target, 1, process, log)
            first_interpreter: int = int(compiler_pid.read_text())
            heartbeat: dict[str, Any] = wait_for_location_health(
                api, test_case.target, {"kind": "heartbeat"}, process, log
            )
            initial_health: dict[str, Any] = published_connection_health(
                api,
                (test_case.target, test_case.expected_connection),
                (first, "startup"),
                process,
                log,
            )
            assert initial_health["report"]["session_id"] == heartbeat["report"]["session_id"]
            staging: Path = project / "sql/models/stg_orders.sql"
            for value in (11, 12, 13):
                _ = staging.write_text(
                    files["sql/models/stg_orders.sql"].replace(
                        "CAST(5 AS INTEGER)", f"CAST({value} AS INTEGER)"
                    )
                )
            second: dict[str, Any] = wait_for_generation(api, test_case.target, 2, process, log)
            assert second["record"]["snapshot_id"] != first["record"]["snapshot_id"]
            assert int(compiler_pid.read_text()) == first_interpreter
            assert "CAST(13 AS INTEGER)" in second["nodes"]["model:stg_orders"]["raw_sql"]
            assert {change["subject_key"] for change in second["changes"]} == {"model:stg_orders"}
            _ = published_connection_health(
                api,
                (test_case.target, test_case.expected_connection),
                (second, "publish"),
                process,
                log,
            )

            _ = staging.write_text("SELECT FROM invalid SQL !\n")
            _ = wait_for_location_health(
                api, test_case.target, {"kind": "compile_failed", "generation": 3}, process, log
            )
            assert current_snapshot(api, test_case.target)["record"] == second["record"]
            _ = staging.write_text(
                files["sql/models/stg_orders.sql"].replace(
                    "CAST(5 AS INTEGER)", "CAST(14 AS INTEGER)"
                )
            )
            recovered: dict[str, Any] = wait_for_generation(api, test_case.target, 3, process, log)
            assert int(compiler_pid.read_text()) == first_interpreter
            assert "CAST(14 AS INTEGER)" in recovered["nodes"]["model:stg_orders"]["raw_sql"]

            _ = (project / calendar).write_text("invalid Python declaration !\n")
            wait_for_log(process, log, "Location reload failed; retaining last good snapshot.")
            _ = wait_for_location_health(
                api, test_case.target, {"kind": "compile_failed", "generation": 4}, process, log
            )
            assert current_snapshot(api, test_case.target)["record"] == recovered["record"]
            write_files(
                project_dir=project,
                files=orchestration
                | {
                    "orchestration/jobs/daily_orders_job.toml": orchestration[
                        "orchestration/jobs/daily_orders_job.toml"
                    ].replace("Build orders.", "Refresh order totals.")
                },
            )
            third: dict[str, Any] = wait_for_generation(api, test_case.target, 4, process, log)
            replacement_interpreter: int = int(compiler_pid.read_text())
            assert replacement_interpreter != first_interpreter
            assert (
                third["documents"]["jobs"]["daily_orders_job"]["description"]
                == "Refresh order totals."
            )
            _ = subprocess.run(
                [
                    "git",
                    "-C",
                    str(project),
                    "-c",
                    "user.name=Orders Contributor",
                    "-c",
                    "user.email=orders@example.com",
                    "commit",
                    "--allow-empty",
                    "-qm",
                    "Record orders",
                ],
                check=True,
                capture_output=True,
            )
            committed: dict[str, Any] = wait_for_generation(api, test_case.target, 5, process, log)
            assert int(compiler_pid.read_text()) == replacement_interpreter
            assert committed["nodes"] == third["nodes"]
            _ = (project / "sqlbuild_project.toml").write_text(
                files["sqlbuild_project.toml"].replace('schema = "main"', 'schema = "reporting"')
            )
            configured: dict[str, Any] = wait_for_generation(api, test_case.target, 6, process, log)
            assert int(compiler_pid.read_text()) == replacement_interpreter
            assert (
                configured["nodes"]["model:orders"]["definition"]["destination"]["schema"]
                == "reporting"
            )
            assert (
                configured["nodes"]["model:orders"]["raw_sql"]
                == committed["nodes"]["model:orders"]["raw_sql"]
            )
            process.terminate()
            assert process.wait(timeout=5) == test_case.expected_stop_code
        with location_process(arguments, log, publications, env=environment) as process:
            restarted: dict[str, Any] = wait_for_generation(
                api, test_case.target, test_case.expected_generation, process, log
            )
            assert int(compiler_pid.read_text()) != replacement_interpreter
            assert restarted["nodes"] == configured["nodes"]
            restarted_health: dict[str, Any] = published_connection_health(
                api,
                (test_case.target, test_case.expected_connection),
                (restarted, "startup"),
                process,
                log,
            )
            assert (
                restarted_health["report"]["session_id"] != initial_health["report"]["session_id"]
            )
            assert datetime.fromisoformat(
                restarted_health["received_at"]
            ) >= datetime.fromisoformat(initial_health["received_at"])
            # Redirected output and compiler cache writes must not feed the input watcher.
            time.sleep(1)
            assert current_snapshot(api, test_case.target)["record"] == restarted["record"]
            process.terminate()
            assert process.wait(timeout=5) == test_case.expected_stop_code
        records: list[dict[str, Any]] = [
            json.loads(line) for line in publications.read_text().splitlines()
        ]
        assert [record["generation"] for record in records] == [1, 2, 3, 4, 5, 6, 7]
        assert api.bearer not in log.read_text() + publications.read_text()
        assert not (project / ".sqlbuild/control.sqlite3").exists()
        assert (project / "warehouse.duckdb").exists() == test_case.expected_connection


@pytest.mark.skipif(sys.platform == "win32", reason="Unix signal and process ownership contract")
@pytest.mark.parametrize(
    "test_case",
    [
        LocationShutdownTestCase(
            "terminate compiling interpreter after repeated heartbeats",
            signal.SIGTERM,
            0,
            2,
            "runtime",
        ),
        LocationShutdownTestCase("interrupt compiling interpreter", signal.SIGINT, 0, 1, "runtime"),
        LocationShutdownTestCase(
            "terminate connection checking interpreter", signal.SIGTERM, 0, 1, "debug"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_busy_location_when_stopped_then_its_interpreter_is_reaped(
    test_case: LocationShutdownTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project: Path = tmp_path / "project"
    child_pid: Path = tmp_path / "interpreter.pid"
    write_files(
        project_dir=project,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + '\n[connections.local]\ndatabase = "warehouse.duckdb"\n'
            + '\n[targets.development]\nschema = "main"\n',
            "python/adapters/slow.py": (
                "import os, sys, time\nfrom pathlib import Path\n"
                f"if {test_case.blocked_command!r} in sys.argv:\n"
                f"    Path({str(child_pid)!r}).write_text(str(os.getpid()))\n"
                "    time.sleep(60)\n"
            ),
        },
    )
    with snapshot_api(tmp_path / "control") as api:
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        log: Path = tmp_path / "location.log"
        arguments: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "serve",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            "development",
        ]
        with location_process(arguments, log, tmp_path / "publications.jsonl") as process:
            interpreter: int = wait_for_interpreter(process, child_pid, log)
            _ = wait_for_location_health(
                api,
                "development",
                {"kind": "heartbeat"},
                process,
                log,
                minimum_reports=test_case.minimum_heartbeats,
            )
            process.send_signal(test_case.signal)
            assert process.wait(timeout=5) == test_case.expected_exit_code
            with pytest.raises(ProcessLookupError):
                os.kill(interpreter, 0)


@pytest.mark.parametrize(
    "test_case",
    [
        LocationDatabaseTestCase(
            "custom database extension", "warehouse.db", 1, 'database = "warehouse.db"'
        ),
        LocationDatabaseTestCase(
            "extensionless database", "warehouse", 1, 'database = "warehouse"'
        ),
        LocationDatabaseTestCase(
            "custom attached database",
            "inventory.db",
            1,
            'database = ":memory:"\nattach = [{path = "inventory.db", alias = "inventory"}]',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_location_using_a_local_database_when_it_is_created_and_written_then_only_source_edits_reload(
    test_case: LocationDatabaseTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + f"\n[connections.local]\n{test_case.connection_toml}\n"
            + '\n[targets.development]\nschema = "main"\n',
        },
    )
    database: Path = project / test_case.database
    assert not database.exists()
    with snapshot_api(tmp_path / "control") as api:
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        log: Path = tmp_path / "location.log"
        arguments: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "serve",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            "development",
        ]
        with location_process(arguments, log, tmp_path / "publications.jsonl") as process:
            baseline: dict[str, Any] = wait_for_generation(
                api, "development", test_case.expected_generation, process, log
            )
            _ = wait_for_location_health(
                api,
                "development",
                {"kind": "connection", "generation": 1, "healthy": True},
                process,
                log,
            )
            assert database.is_file()
            with duckdb.connect(str(database)) as connection:
                _ = connection.execute(
                    "CREATE TABLE orders (order_id INTEGER); INSERT INTO orders VALUES (17), (23)"
                )
                assert connection.execute("SELECT sum(order_id) FROM orders").fetchone() == (40,)
                time.sleep(1)
                assert current_snapshot(api, "development")["record"] == baseline["record"]
            time.sleep(1)
            assert current_snapshot(api, "development")["record"] == baseline["record"]


@pytest.mark.parametrize(
    "test_case",
    [
        LocationRecallStoreTestCase(
            description="a SQLite Recall store inside the project",
            store_path="recall-store.sqlite3",
            touched="sql/models/orders.sql",
            quiet_seconds=12,
            broken_sql="SELECT FROM invalid SQL !\n",
            edit=("CAST(amount AS BIGINT) AS amount", "CAST(amount AS BIGINT) AS amount, 1 AS rev"),
            expected_compiles_while_quiet=1,
            expected_skips=1,
            expected_failed_generation=2,
            expected_reverted_generation=2,
            expected_edited_generation=3,
            expected_restart_generation=4,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_recall_store_inside_the_project_when_serving_then_only_startup_and_real_changes_publish(
    test_case: LocationRecallStoreTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + '\n[connections.local]\ndatabase = "warehouse.duckdb"\n'
            + f'\n[connections.history]\nadapter = "sqlite"\npath = "{test_case.store_path}"\n'
            + '\n[recall]\nwrite_connection = "history"\nread_connection = "history"\n'
            + '\n[targets.development]\nschema = "main"\nconnection = "local"\n',
        },
    )
    with snapshot_api(tmp_path / "control") as api:
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        arguments: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "serve",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            "development",
        ]
        log: Path = tmp_path / "location.log"
        with location_process(arguments, log, tmp_path / "publications.jsonl") as process:
            baseline: dict[str, Any] = wait_for_generation(api, "development", 1, process, log)
            _ = wait_for_location_health(
                api,
                "development",
                {"kind": "connection", "generation": 1, "healthy": True},
                process,
                log,
            )
            time.sleep(test_case.quiet_seconds)
            quiet: dict[str, Any] = current_snapshot(api, "development")
            quiet_compiles: int = log.read_text().count("Compiling location generation")
            touched: Path = project / test_case.touched
            os.utime(touched, ns=(time.time_ns(), time.time_ns() + 1_000_000_000))
            wait_for_log(process, log, "nothing was published")
            after_touch: dict[str, Any] = current_snapshot(api, "development")
            original: str = touched.read_text()
            _ = touched.write_text(test_case.broken_sql)
            _ = wait_for_location_health(
                api,
                "development",
                {"kind": "compile_failed", "generation": test_case.expected_failed_generation},
                process,
                log,
            )
            _ = touched.write_text(original)
            reverted: dict[str, Any] = wait_for_generation(
                api, "development", test_case.expected_reverted_generation, process, log
            )
            _ = touched.write_text(original.replace(*test_case.edit))
            edited: dict[str, Any] = wait_for_generation(
                api, "development", test_case.expected_edited_generation, process, log
            )
        first_run: str = log.read_text()
        restart_log: Path = tmp_path / "restarted.log"
        with location_process(arguments, restart_log, tmp_path / "restarted.jsonl") as process:
            restarted: dict[str, Any] = wait_for_generation(
                api, "development", test_case.expected_restart_generation, process, restart_log
            )

    kept: Path = (
        project / ".sqlbuild" / "snapshots" / api.location_id / baseline["record"]["snapshot_id"]
    )
    assert (
        (project / test_case.store_path).is_file(),
        quiet["record"],
        quiet_compiles,
        kept.is_dir(),
        "could not be kept" in first_run,
        after_touch["record"],
        first_run.count("nothing was published"),
        reverted["record"]["manifest_digest"],
        edited["record"]["manifest_digest"] != baseline["record"]["manifest_digest"],
        restarted["record"]["manifest_digest"],
    ) == (
        True,
        baseline["record"],
        test_case.expected_compiles_while_quiet,
        True,
        False,
        baseline["record"],
        test_case.expected_skips,
        baseline["record"]["manifest_digest"],
        True,
        edited["record"]["manifest_digest"],
    ), first_run
