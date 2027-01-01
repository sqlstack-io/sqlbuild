"""Real compile, native transport, authenticated server and durable publication."""

import json
import os
import shutil
import socket
import sqlite3
import subprocess
import sys
from pathlib import Path
from typing import Any
from urllib.parse import quote
from urllib.request import Request, urlopen

import pytest
from _pytest.capture import CaptureResult

from sqlbuild._native import (
    DiscoveredProjectInputs,
    NativeOrchestrationSnapshot,
    build_compiled_project,
    build_orchestration_snapshot,
    discover_project_inputs,
    run_cli,
)
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.compiler.compile.types import CompiledProjectView
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import (
    METADATA,
    PUBLISHABLE_FILES,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    ConfigFolderPublicationTestCase,
    DatabaseFileSpellingTestCase,
    PlainHttpWarningTestCase,
    SemanticPublicationTestCase,
    SnapshotPublicationTestCase,
    SqlTestListingTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    RejectedPublicationOutput,
    bearer_headers,
    current_snapshot,
    publish_generation,
    snapshot_api,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    person_read,
    provision_person,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        SnapshotPublicationTestCase(
            description="ordinary target",
            target="development",
            expected_generation=2,
            expected_nodes=frozenset(
                {
                    "model:int_edge_job_variables",
                    "model:int_edge_ticket_tokens",
                    "model:orders",
                    "model:stg_orders",
                    "udf:udf__ticket_token",
                }
            ),
        ),
        SnapshotPublicationTestCase(
            description="target requiring URL path encoding",
            target="preview #1",
            expected_generation=2,
            expected_nodes=frozenset(
                {
                    "model:int_edge_job_variables",
                    "model:int_edge_ticket_tokens",
                    "model:orders",
                    "model:stg_orders",
                    "udf:udf__ticket_token",
                }
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_retained_compiler_data_when_publishing_then_http_updates_atomically_and_rejections_keep_last_good(
    test_case: SnapshotPublicationTestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "project"
    duckshop: Path = Path("benchmarks/duckshop/project")
    files: dict[str, str] = (
        PUBLISHABLE_FILES
        | {
            path.relative_to(duckshop).as_posix(): path.read_text()
            for path in [
                *(duckshop / "orchestration").rglob("*.py"),
                *(duckshop / "orchestration").rglob("*.toml"),
            ]
        }
        | {
            # DuckShop's edge-case jobs take these job concurrency limits and name the edge target, which its project file declares.
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + "\n[job_concurrency_limits]\nedge_inventory_limit = 1\nedge_products_limit = 1\n"
            + f'\n[targets.{json.dumps(test_case.target)}]\nschema = "main"\n'
            + '\n[targets.edge]\nschema = "main"\n',
            "sql/models/orders.sql": PUBLISHABLE_FILES["sql/models/orders.sql"].replace(
                "MODEL (", "MODEL (tags ['edge_case'],", 1
            ),
            # DuckShop's excluded-functions job names this model and excludes its functions.
            "sql/models/int_edge_ticket_tokens.sql": (
                "MODEL (description 'Ticket tokens.');\nSELECT 1 AS ticket_id\n"
            ),
            # DuckShop's job variables job names this model.
            "sql/models/int_edge_job_variables.sql": (
                "MODEL (description 'Job variables.');\nSELECT 1 AS line_id\n"
            ),
            "sql/functions/sql/udf__ticket_token.sql": (
                'FUNCTION (\n  description "Token",\n  arguments (ticket_id INTEGER),\n'
                "  returns INTEGER,\n);\n\nticket_id + 1\n"
            ),
        }
    )
    write_files(project_dir=project_dir, files=files)
    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=project_dir)
    project: CompiledProjectView = build_compiled_project(
        discovered_inputs=discovered,
        adapter=DuckDbAdapter(),
        selected_target=test_case.target,
        resolved_connection={"database": "warehouse", "schema": "main"},
    )
    assert not any(item.severity == "error" for item in project.diagnostics)
    with snapshot_api(tmp_path / "control") as api:
        metadata: dict[str, Any] = METADATA | {
            "location_id": api.location_id,
            "target": test_case.target,
        }
        first: NativeOrchestrationSnapshot = build_orchestration_snapshot(
            project, json.dumps(metadata), project_dir, discovered_inputs=discovered
        )
        record: dict[str, Any] = json.loads(first.publish(api.url, api.bearer))
        assert record["generation"] == 1
        assert record["location_id"] == api.location_id
        initial: dict[str, Any] = current_snapshot(api, test_case.target)
        assert frozenset(initial["nodes"]) == test_case.expected_nodes
        assert initial["nodes"]["model:orders"]["definition"]["deps"] == ["model:stg_orders"]
        edited: dict[str, str] = files | {
            "sql/models/stg_orders.sql": PUBLISHABLE_FILES["sql/models/stg_orders.sql"].replace(
                "CAST(5 AS INTEGER)", "CAST(9 AS INTEGER)"
            )
        }
        write_files(project_dir=project_dir, files=edited)
        discovered = discover_project_inputs(project_dir=project_dir)
        changed: CompiledProjectView = build_compiled_project(
            discovered_inputs=discovered,
            adapter=DuckDbAdapter(),
            selected_target=test_case.target,
            resolved_connection={"database": "warehouse", "schema": "main"},
        )
        next_snapshot: NativeOrchestrationSnapshot = build_orchestration_snapshot(
            changed,
            json.dumps(metadata | {"generation": 2}),
            project_dir,
            discovered_inputs=discovered,
        )
        updated: dict[str, Any] = json.loads(next_snapshot.publish(api.url, api.bearer))
        assert updated["generation"] == test_case.expected_generation
        assert updated["snapshot_id"] != record["snapshot_id"]
        with pytest.raises(RuntimeError, match="HTTP 409"):
            _ = first.publish(api.url, api.bearer)
        with pytest.raises(RuntimeError, match="HTTP 401"):
            _ = next_snapshot.publish(api.url, "invalid-credential")
        current: dict[str, Any] = current_snapshot(api, test_case.target)
        assert current["record"] == updated
        assert "CAST(9 AS INTEGER)" in current["nodes"]["model:stg_orders"]["raw_sql"]
        request: Request = Request(
            f"{api.url}/api/locations/{api.location_id}/targets/"
            f"{quote(test_case.target, safe='')}/triggers",
            headers={**bearer_headers(api.bearer)},
        )
        with urlopen(request, timeout=5) as response:
            triggers: list[dict[str, Any]] = json.load(response)
        by_name: dict[str, dict[str, Any]] = {trigger["name"]: trigger for trigger in triggers}
        assert len(triggers) == 4
        assert set(by_name) == {
            "edge_snapshot_orders_job",
            "edge_platform_orders_sensor",
            "edge_job_outcomes_sensor",
            "edge_group_outcomes_sensor",
        }
        scheduled: dict[str, Any] = by_name["edge_snapshot_orders_job"]
        assert scheduled["status"] == "paused"
        assert scheduled["definition_json"]["starts_at"] == "2026-07-02T19:47:23.456789Z"
        assert scheduled["definition_json"]["default_status"] == "paused"
        assert by_name["edge_platform_orders_sensor"]["status"] == "paused"
        assert (
            by_name["edge_platform_orders_sensor"]["definition_json"]["default_status"] == "paused"
        )
        assert by_name["edge_platform_orders_sensor"]["definition_json"]["when"] == {
            "kind": "platform_event",
            "kinds": ["tick_overdue", "location_broken", "launch_failed", "recall_run_lost"],
        }
        assert by_name["edge_job_outcomes_sensor"]["definition_json"]["when"] == {
            "kind": "run_event",
            "job_key": "edge_snapshot_orders_job",
            "kinds": ["warn", "failed"],
        }
        assert by_name["edge_group_outcomes_sensor"]["definition_json"]["when"] == {
            "kind": "run_event",
            "job_key": "edge_snapshot_job_group",
            "kinds": ["completed"],
            "executed_successfully": ["model:orders"],
            "scopes": ["full", "rerun_of_failures", "filtered"],
        }
        assert by_name["edge_job_outcomes_sensor"]["status"] == "paused"
        assert by_name["edge_group_outcomes_sensor"]["status"] == "paused"


@pytest.mark.parametrize(
    "test_case",
    [
        SnapshotPublicationTestCase(
            description="configured development target",
            target="development",
            expected_generation=2,
            expected_nodes=frozenset({"model:orders", "model:stg_orders"}),
        ),
        SnapshotPublicationTestCase(
            description="configured target with encoded path characters",
            target="preview #1",
            expected_generation=2,
            expected_nodes=frozenset({"model:orders", "model:stg_orders"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_code_location_when_publishing_from_cli_then_compilation_isolated_from_store_and_failed_edits_keep_last_good(
    test_case: SnapshotPublicationTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    project_dir: Path = tmp_path / "project"
    files: dict[str, str] = PUBLISHABLE_FILES | {
        "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
        + '\n[connections.local]\ndatabase = "warehouse.duckdb"\n'
        + f'\n[targets.{json.dumps(test_case.target)}]\nschema = "main"\n',
        "orchestration/jobs/daily_orders_job.toml": (
            'name = "daily_orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
        ),
    }
    write_files(project_dir=project_dir, files=files)
    _ = subprocess.run(["git", "init", "-q", str(project_dir)], check=True, capture_output=True)
    _ = subprocess.run(
        [
            "git",
            "-C",
            str(project_dir),
            "-c",
            "user.name=Orders Contributor",
            "-c",
            "user.email=orders@example.com",
            "commit",
            "--allow-empty",
            "-qm",
            "Initial orders",
        ],
        check=True,
        capture_output=True,
    )
    monkeypatch.setenv("SQLBUILD_CONTROL_DATABASE_URL", "unsupported://must-not-open")
    with snapshot_api(tmp_path / "control") as api:
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        arguments: list[str] = [
            "--no-color",
            "--project-dir",
            str(project_dir),
            "location",
            "publish",
            "--server",
            api.url,
            "--location-id",
            api.location_id,
            "--target",
            test_case.target,
            "--image-id",
            "sha256:synthetic-orders-image",
        ]
        assert run_cli([*arguments, "--generation", "1"]) == 0
        first_output: CaptureResult[str] = capsys.readouterr()
        first: dict[str, Any] = json.loads(first_output.out)
        assert first["generation"] == 1
        assert "Location snapshot published in" in first_output.err
        initial: dict[str, Any] = current_snapshot(api, test_case.target)
        assert frozenset(initial["nodes"]) == test_case.expected_nodes
        assert initial["documents"]["jobs"]["daily_orders_job"]["selection"] == ["model:orders"]
        assert "semantic" not in initial["documents"]
        assert not (project_dir / ".sqlbuild/control.sqlite3").exists()
        assert not (project_dir / "warehouse.duckdb").exists()
        with sqlite3.connect(tmp_path / "control/.sqlbuild/control.sqlite3") as connection:
            metadata: tuple[str, int, str, str] | None = connection.execute(
                "SELECT git_revision, git_dirty, git_author, image_id FROM sqb_snapshots WHERE snapshot_id=?",
                (first["snapshot_id"],),
            ).fetchone()
        assert metadata is not None
        assert len(metadata[0]) == 40
        assert metadata[1:] == (1, "Orders Contributor", "sha256:synthetic-orders-image")

        staging: Path = project_dir / "sql/models/stg_orders.sql"
        _ = staging.write_text(
            files["sql/models/stg_orders.sql"].replace("CAST(5 AS INTEGER)", "CAST(11 AS INTEGER)")
        )
        assert run_cli([*arguments, "--generation", "2"]) == 0
        second_output: CaptureResult[str] = capsys.readouterr()
        second: dict[str, Any] = json.loads(second_output.out)
        assert second["generation"] == test_case.expected_generation
        updated: dict[str, Any] = current_snapshot(api, test_case.target)
        assert {change["subject_key"] for change in updated["changes"]} == {"model:stg_orders"}
        assert "CAST(11 AS INTEGER)" in updated["nodes"]["model:stg_orders"]["raw_sql"]

        _ = staging.write_text("SELECT FROM\n")
        assert run_cli([*arguments, "--generation", "3"]) != 0
        failed_output: CaptureResult[str] = capsys.readouterr()
        assert not failed_output.out
        assert "Location command failed." in failed_output.err
        assert current_snapshot(api, test_case.target)["record"] == second

        _ = staging.write_text(files["sql/models/stg_orders.sql"])
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", "invalid-credential")
        assert run_cli([*arguments, "--generation", "3"]) != 0
        rejected_output: CaptureResult[str] = capsys.readouterr()
        assert not rejected_output.out
        assert "HTTP 401" in rejected_output.err
        assert api.bearer not in "".join(
            (
                first_output.out,
                first_output.err,
                second_output.out,
                second_output.err,
                failed_output.err,
                rejected_output.err,
            )
        )
        assert current_snapshot(api, test_case.target)["record"] == second

        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        with socket.socket() as unavailable:
            unavailable.bind(("127.0.0.1", 0))
            disconnected: list[str] = list(arguments)
            disconnected[arguments.index("--server") + 1] = (
                f"http://127.0.0.1:{unavailable.getsockname()[1]}"
            )
            assert run_cli([*disconnected, "--generation", "3"]) != 0
        transport_output: CaptureResult[str] = capsys.readouterr()
        assert not transport_output.out
        assert "generation 3 may already be published" in transport_output.err
        assert current_snapshot(api, test_case.target)["record"] == second

        with monkeypatch.context() as result_scope:
            result_scope.setattr("sys.stdout", RejectedPublicationOutput())
            assert run_cli([*arguments, "--generation", "3"]) != 0
        delivery_output: CaptureResult[str] = capsys.readouterr()
        assert "was published, but result delivery failed" in delivery_output.err
        assert current_snapshot(api, test_case.target)["record"]["generation"] == 3


@pytest.mark.parametrize(
    "test_case",
    [
        ConfigFolderPublicationTestCase(
            description="connection and target in config folder files",
            folder_files={
                "config/connections.toml": (
                    '[connections.local]\ndatabase = "folder_warehouse.duckdb"\n'
                ),
                "config/targets/development.toml": '[targets.development]\nschema = "main"\n',
            },
            expected_host_suffix="/folder_warehouse.duckdb",
            expected_nodes=frozenset({"model:orders", "model:stg_orders"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_project_split_into_its_config_folder_when_publishing_with_installed_sqb_then_the_server_holds_the_folder_settings(
    test_case: ConfigFolderPublicationTestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "project"
    write_files(
        project_dir=project_dir,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": 'config_dir = "config"\n'
            + PUBLISHABLE_FILES["sqlbuild_project.toml"],
            **test_case.folder_files,
        },
    )
    executable: str = str(Path(sys.executable).with_name("sqb"))
    with snapshot_api(tmp_path / "control") as api:
        published: subprocess.CompletedProcess[str] = subprocess.run(
            [
                executable,
                "--no-color",
                "--project-dir",
                str(project_dir),
                "location",
                "publish",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                "development",
                "--image-id",
                "sha256:synthetic-orders-image",
                "--generation",
                "1",
            ],
            env=os.environ
            | {
                "SQLBUILD_LOCATION_TOKEN": api.bearer,
                "SQLBUILD_CONTROL_DATABASE_URL": "unsupported://must-not-open",
            },
            capture_output=True,
            text=True,
            check=False,
        )
        assert published.returncode == 0, published.stdout + published.stderr
        snapshot: dict[str, Any] = current_snapshot(api, "development")

    assert json.loads(published.stdout)["generation"] == 1
    assert frozenset(snapshot["nodes"]) == test_case.expected_nodes
    assert snapshot["documents"]["connection"]["host"].endswith(test_case.expected_host_suffix)


@pytest.mark.parametrize(
    "test_case",
    [
        PlainHttpWarningTestCase(
            description="a loopback server gets the token without a warning",
            host="127.0.0.1",
            expected_warnings=0,
        ),
        PlainHttpWarningTestCase(
            description="a plain-HTTP server on another address is warned about once per process",
            host="0.0.0.0",
            expected_warnings=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_plain_http_server_when_a_location_publishes_then_only_a_non_loopback_origin_warns_once(
    test_case: PlainHttpWarningTestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "project"
    write_files(
        project_dir=project_dir,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + '\n[connections.local]\ndatabase = "warehouse.duckdb"\n'
            + '\n[targets.development]\nschema = "main"\n',
        },
    )
    with snapshot_api(tmp_path / "control", server_arguments=("--host", "0.0.0.0")) as api:
        result: subprocess.CompletedProcess[str] = subprocess.run(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--no-color",
                "--project-dir",
                str(project_dir),
                "location",
                "publish",
                "--server",
                f"http://{test_case.host}:{api.url.rpartition(':')[2]}",
                "--location-id",
                api.location_id,
                "--target",
                "development",
                "--generation",
                "1",
            ],
            capture_output=True,
            text=True,
            timeout=120,
            env=os.environ
            | {
                "SQLBUILD_LOCATION_TOKEN": api.bearer,
                "SQLBUILD_CONTROL_DATABASE_URL": "unsupported://must-not-open",
            },
        )
    assert result.returncode == 0, result.stderr
    assert api.bearer not in result.stderr
    assert result.stderr.count("travels unencrypted over HTTP") == test_case.expected_warnings


@pytest.mark.parametrize(
    "test_case",
    [
        DatabaseFileSpellingTestCase(
            description="a parent-folder step",
            other_spelling="sql/../warehouse.duckdb",
            expected_distinct_hosts=1,
        ),
        DatabaseFileSpellingTestCase(
            description="a linked folder",
            other_spelling="../alias/warehouse.duckdb",
            expected_distinct_hosts=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_targets_spelling_one_database_file_differently_when_published_then_both_name_the_same_resolved_file(
    test_case: DatabaseFileSpellingTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files=PUBLISHABLE_FILES
        | {
            "sqlbuild_project.toml": PUBLISHABLE_FILES["sqlbuild_project.toml"]
            + '\n[connections.local]\ndatabase = "warehouse.duckdb"\n'
            + f"[connections.other]\ndatabase = {json.dumps(test_case.other_spelling)}\n"
            + '[targets.development]\nconnection = "local"\nschema = "main"\n'
            + '[targets.staging]\nconnection = "other"\nschema = "staging"\n'
        },
    )
    (tmp_path / "alias").symlink_to(project, target_is_directory=True)
    hosts: list[str] = []
    with snapshot_api(tmp_path / "control") as api:
        # Before and after a build creates the file, both targets name it the same way.
        for generation in (1, 2):
            for target in ("development", "staging"):
                published: subprocess.CompletedProcess[str] = publish_generation(
                    project, api, generation, target
                )
                assert published.returncode == 0, published.stderr
                hosts.append(current_snapshot(api, target)["documents"]["connection"]["host"])
            (project / "warehouse.duckdb").touch()
    assert len(set(hosts)) == test_case.expected_distinct_hosts, hosts
    assert hosts[0] == str((project / "warehouse.duckdb").resolve()), hosts


@pytest.mark.parametrize(
    "test_case",
    [
        SqlTestListingTestCase(
            description="DuckShop",
            project=Path("benchmarks/duckshop/project"),
            target="dev",
            expected_unlisted_reads_and_unknown=(set(), True, set()),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_published_project_when_listing_its_nodes_then_every_sql_test_lists_the_nodes_it_reads(
    test_case: SqlTestListingTestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "project"
    _ = shutil.copytree(test_case.project, project_dir)
    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=project_dir)
    project: CompiledProjectView = build_compiled_project(
        discovered_inputs=discovered,
        adapter=SnowflakeAdapter(),
        selected_target=test_case.target,
        resolved_connection={"database": "DUCKSHOP", "schema": "DEV"},
    )
    with snapshot_api(
        tmp_path / "control", server_arguments=("--password-origin", "https://control.example.com")
    ) as api:
        metadata: dict[str, Any] = METADATA | {
            "location_id": api.location_id,
            "target": test_case.target,
        }
        snapshot: NativeOrchestrationSnapshot = build_orchestration_snapshot(
            project, json.dumps(metadata), project_dir, discovered_inputs=discovered
        )
        _ = snapshot.publish(api.url, api.bearer)
        reader: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-reader"
        )
        nodes: list[dict[str, Any]] = person_read(
            api,
            f"/api/control/locations/{api.location_id}/targets/{test_case.target}/nodes",
            session=person_login(api, reader["name"]),
        )
    dependencies: dict[str, list[str]] = {node["node_key"]: node["dependencies"] for node in nodes}
    test_keys: set[str] = {
        f"{test.key.resource_type!s}:{test.key.name}" for test in project.sql_tests
    }
    read: list[list[str]] = [dependencies.get(key, []) for key in sorted(test_keys)]
    assert test_keys
    assert (
        test_keys - dependencies.keys(),
        min(map(len, read)) > 0,
        set[str]().union(*read) - dependencies.keys(),
    ) == test_case.expected_unlisted_reads_and_unknown


@pytest.mark.parametrize(
    "test_case",
    [
        SemanticPublicationTestCase(
            description="model headers, semantic files and the time spine",
            fixture="benchmarks/duckshop/edge_cases/semantic_layer",
            target="dev",
            expected_document_file="target/semantic.json",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_project_with_semantics_when_a_location_publishes_then_its_snapshot_holds_the_compiled_semantic_layer(
    test_case: SemanticPublicationTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    project_dir: Path = tmp_path / "project"
    _ = shutil.copytree(Path(__file__).resolve().parents[7] / test_case.fixture, project_dir)
    (project_dir / "storage").mkdir(exist_ok=True)
    assert run_cli(["--no-color", "--project-dir", str(project_dir), "compile", "--manifest"]) == 0
    _ = capsys.readouterr()
    compiled: dict[str, Any] = json.loads(
        (project_dir / test_case.expected_document_file).read_text(encoding="utf-8")
    )
    monkeypatch.setenv("SQLBUILD_CONTROL_DATABASE_URL", "unsupported://must-not-open")
    with snapshot_api(tmp_path / "control") as api:
        monkeypatch.setenv("SQLBUILD_LOCATION_TOKEN", api.bearer)
        published: int = run_cli(
            [
                "--no-color",
                "--project-dir",
                str(project_dir),
                "location",
                "publish",
                "--server",
                api.url,
                "--location-id",
                api.location_id,
                "--target",
                test_case.target,
                "--image-id",
                "sha256:synthetic-semantic-image",
                "--generation",
                "1",
            ]
        )
        assert published == 0, f"{test_case.description}: {capsys.readouterr().err}"
        documents: dict[str, Any] = current_snapshot(api, test_case.target)["documents"]
    assert documents["semantic"] == compiled, test_case.description
