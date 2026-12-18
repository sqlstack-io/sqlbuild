import json
import sqlite3
import subprocess
from importlib.metadata import version
from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.cli.recall._test_types import (
    BehindStoreTestCase,
    LayeredConnectionsTestCase,
    MissingEnvFileTestCase,
    ReadOnlyReaderTestCase,
    RecallConnectionErrorTestCase,
    SlowInterpreterExitTestCase,
    SplitCredentialsTestCase,
    UnsetWriterVariableTestCase,
)
from tests.integration.src.sqlbuild.cli.recall.helpers import (
    DEPLOYMENT_TARGET_TOML,
    INCOMPLETE_HISTORY,
    NATIVE_SQB,
    ORDERS_MODEL,
    OWN_LOGIN_LOCAL_TOML,
    SPLIT_CREDENTIALS_TOML,
    UNANSWERED_STORE_TOML,
    make_store_behind,
    recall_rows,
    run,
    run_program,
    shared_store_project,
    slow_exit_site,
    store_schema,
    unanswered_store_port,
    write_project,
)

_STORE: dict[str, str] = {"ORDERS_RECALL_STORE": "history.sqlite3"}
_MISSING_FILE: str = (
    "env file deploy/prod.env does not exist (set by [targets.prod] env_file in "
    "sqlbuild_project.toml)"
)


@pytest.mark.parametrize(
    "test_case",
    [
        RecallConnectionErrorTestCase(
            description="the removed connection key names its replacements on a build",
            recall_toml='[recall]\nconnection = "history"\n',
            args=("build",),
            expected_message=(
                "recall.connection was replaced by write_connection and read_connection: "
                'set write_connection = "history" and read_connection = "history"'
            ),
        ),
        RecallConnectionErrorTestCase(
            description="the removed connection key fails recall queries too",
            recall_toml='[targets.dev.recall]\nconnection = "history"\n',
            args=("recall", "query", "SELECT 1"),
            expected_message="targets.dev.recall.connection was replaced by write_connection",
        ),
        RecallConnectionErrorTestCase(
            description="a write connection without a read connection is rejected",
            recall_toml='[recall]\nwrite_connection = "history"\n',
            args=("build",),
            expected_message="recall.write_connection requires recall.read_connection",
        ),
        RecallConnectionErrorTestCase(
            description="a misspelled write connection fails the build",
            recall_toml=(
                '[recall]\nwrite_connection = "histroy_writer"\nread_connection = "history"\n'
            ),
            args=("build",),
            expected_message="error[C975]: recall.write_connection names unknown connection",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_recall_connections_when_running_then_the_command_fails_naming_the_keys(
    test_case: RecallConnectionErrorTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(
        tmp_path / "orders_shop",
        extra_toml=(
            '\n[connections.history]\nadapter = "sqlite"\npath = "history.sqlite3"\n\n'
            + test_case.recall_toml
        ),
    )

    completed: subprocess.CompletedProcess[bytes] = run(project_dir, *test_case.args)

    assert completed.returncode != 0
    assert test_case.expected_message in completed.stderr.decode(errors="replace")
    assert not (project_dir / "history.sqlite3").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        ReadOnlyReaderTestCase(
            description="a reader sees shared history and records its own runs locally",
            expected_shared_invocations=[["build", "completed"]],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_only_a_read_connection_when_running_then_reads_are_shared_and_writes_local(
    test_case: ReadOnlyReaderTestCase, tmp_path: Path
) -> None:
    store: Path = tmp_path / "shared" / "history.sqlite3"
    writer: Path = shared_store_project(
        parent=tmp_path / "writer",
        store=store,
        keys='write_connection = "history"\nread_connection = "history"\n',
    )
    assert run(writer, "build").returncode == 0
    reader: Path = shared_store_project(
        parent=tmp_path / "reader", store=store, keys='read_connection = "history"\n'
    )
    schema_before: list[tuple[object, ...]] = store_schema(store)

    built: subprocess.CompletedProcess[bytes] = run(reader, "build")
    shared: list[list[object]] = recall_rows(reader, "SELECT command, status FROM invocations")

    assert built.returncode == 0, built.stderr.decode(errors="replace")
    assert b"Recall" not in built.stderr
    assert shared == test_case.expected_shared_invocations
    assert (reader / "logs" / "recall.sqlite3").exists()
    assert store_schema(store) == schema_before


@pytest.mark.parametrize(
    "test_case",
    [
        BehindStoreTestCase(
            description="readers print the upgrade without applying it, and it applies cleanly",
            expected_ddl_fragments=(
                'ALTER TABLE "recall_heartbeats" ADD COLUMN "subcommand" TEXT;',
                'DROP VIEW IF EXISTS "invocations";',
                'CREATE VIEW IF NOT EXISTS "invocations" AS',
                'INSERT OR IGNORE INTO "recall_meta"',
                f"'{version('sqlbuild')}', strftime(",
            ),
            expected_up_to_date_note="is up to date with this SQLBuild version",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_store_one_version_behind_when_read_then_no_ddl_runs_and_the_printed_ddl_applies(
    test_case: BehindStoreTestCase, tmp_path: Path
) -> None:
    store: Path = tmp_path / "shared" / "history.sqlite3"
    project_dir: Path = shared_store_project(
        parent=tmp_path,
        store=store,
        keys='write_connection = "history"\nread_connection = "history"\n',
    )
    assert run(project_dir, "build").returncode == 0
    make_store_behind(store)
    schema_before: list[tuple[object, ...]] = store_schema(store)

    queried: subprocess.CompletedProcess[bytes] = run(
        project_dir, "recall", "query", "SELECT count(*) FROM recall_invocations"
    )
    printed: subprocess.CompletedProcess[bytes] = run(project_dir, "recall", "schema", "--ddl")
    schema_after_reads: list[tuple[object, ...]] = store_schema(store)
    with sqlite3.connect(store) as connection:
        connection.executescript(printed.stdout.decode())
    repeated: subprocess.CompletedProcess[bytes] = run(project_dir, "recall", "schema", "--ddl")
    rebuilt: subprocess.CompletedProcess[bytes] = run(project_dir, "build")

    ddl: str = printed.stdout.decode()
    assert (queried.returncode, printed.returncode, repeated.returncode) == (0, 0, 0)
    assert schema_after_reads == schema_before
    assert [fragment in ddl for fragment in test_case.expected_ddl_fragments] == [
        True for _ in test_case.expected_ddl_fragments
    ]
    assert "CREATE TABLE" not in ddl
    assert repeated.stdout == b""
    assert test_case.expected_up_to_date_note in repeated.stderr.decode()
    assert rebuilt.returncode == 0
    assert b"Recall" not in rebuilt.stderr
    assert recall_rows(project_dir, "SELECT count(*) FROM invocations") == [[2]]


@pytest.mark.parametrize(
    "test_case",
    [
        SplitCredentialsTestCase(
            description="the writer needs only its variable and the reader only its own",
            writer_environment={"ORDERS_RECALL_WRITER_PATH": "history.sqlite3"},
            reader_environment={"ORDERS_RECALL_READER_PATH": "history.sqlite3"},
            expected_invocations=[["build", "completed"]],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_split_credentials_when_each_side_runs_then_it_resolves_only_its_connection(
    test_case: SplitCredentialsTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(
        tmp_path / "orders_shop",
        extra_toml=SPLIT_CREDENTIALS_TOML,
    )

    built: subprocess.CompletedProcess[bytes] = run(
        project_dir, "build", **test_case.writer_environment
    )
    read: subprocess.CompletedProcess[bytes] = run(
        project_dir,
        "recall",
        "query",
        "--json",
        "SELECT command, status FROM invocations",
        **test_case.reader_environment,
    )

    assert built.returncode == 0, built.stderr.decode(errors="replace")
    assert read.returncode == 0, read.stderr.decode(errors="replace")
    assert json.loads(read.stdout)["rows"] == test_case.expected_invocations
    assert not (project_dir / "logs" / "recall.sqlite3").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        LayeredConnectionsTestCase(
            description="a local read connection completes the project's write connection",
            project_toml='[recall]\nwrite_connection = "history"\n',
            local_toml='[recall]\nread_connection = "history"\n',
            expected_invocations=[["build", "completed"]],
        ),
        LayeredConnectionsTestCase(
            description="a target's write connection is completed by the project's read connection",
            project_toml=(
                '[recall]\nread_connection = "history"\n'
                '[targets.dev.recall]\nwrite_connection = "history"\n'
            ),
            local_toml="",
            expected_invocations=[["build", "completed"]],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_connections_split_across_layers_when_building_then_history_is_recorded(
    test_case: LayeredConnectionsTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(
        tmp_path / "orders_shop",
        extra_toml=(
            '\n[connections.history]\nadapter = "sqlite"\npath = "history.sqlite3"\n\n'
            + test_case.project_toml
        ),
    )
    _ = (project_dir / "sqlbuild_local.toml").write_text(test_case.local_toml)

    built: subprocess.CompletedProcess[bytes] = run(project_dir, "build")

    assert built.returncode == 0, built.stderr.decode(errors="replace")
    assert (
        recall_rows(project_dir, "SELECT command, status FROM invocations")
        == test_case.expected_invocations
    )
    assert (project_dir / "history.sqlite3").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        UnsetWriterVariableTestCase(
            description="an unset writer variable skips recording without failing the build",
            expected_exit_code=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unset_writer_variable_when_building_then_the_command_still_succeeds(
    test_case: UnsetWriterVariableTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(tmp_path / "orders_shop", extra_toml=SPLIT_CREDENTIALS_TOML)

    built: subprocess.CompletedProcess[bytes] = run(project_dir, "build")

    assert built.returncode == test_case.expected_exit_code, built.stderr.decode(errors="replace")
    assert not (project_dir / "history.sqlite3").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        MissingEnvFileTestCase(
            description="a store query of the deployment target runs without its env file",
            command=(
                "recall",
                "query",
                "--json",
                "--target",
                "prod",
                "SELECT command FROM invocations",
            ),
            environment=_STORE,
            expected_returncode=0,
            expected_stdout_fragments=('"rows":[["build"]]',),
            expected_stderr_fragments=(),
            unexpected_stderr_fragments=("env file",),
        ),
        MissingEnvFileTestCase(
            description="the store schema of the deployment target lists the views",
            command=("recall", "schema", "--json", "--target", "prod"),
            environment=_STORE,
            expected_returncode=0,
            expected_stdout_fragments=('"invocations"',),
            expected_stderr_fragments=(),
            unexpected_stderr_fragments=("env file",),
        ),
        MissingEnvFileTestCase(
            description="the output of the deployment target's last run prints",
            command=("recall", "output", "--target", "prod"),
            environment=_STORE,
            expected_returncode=0,
            expected_stdout_fragments=("Completed successfully",),
            expected_stderr_fragments=(),
            unexpected_stderr_fragments=("env file",),
        ),
        MissingEnvFileTestCase(
            description="a read connection that needs a variable from the file warns once",
            command=("recall", "query", "--target", "prod", "SELECT 1"),
            environment={},
            expected_returncode=1,
            expected_stdout_fragments=(),
            expected_stderr_fragments=(
                f"warning: {_MISSING_FILE}, so ORDERS_RECALL_STORE, which the Recall read "
                "connection uses, is unset",
                "references unset environment variable ORDERS_RECALL_STORE",
            ),
            unexpected_stderr_fragments=(),
        ),
        MissingEnvFileTestCase(
            description="a warehouse read of the deployment target needs its env file",
            command=("recall", "query", "--backend", "warehouse", "--target", "prod", "SELECT 1"),
            environment=_STORE,
            expected_returncode=1,
            expected_stdout_fragments=(),
            expected_stderr_fragments=(
                f"error: {_MISSING_FILE}",
                "add a target in sqlbuild_local.toml with your connection and its schema",
            ),
            unexpected_stderr_fragments=(),
        ),
        MissingEnvFileTestCase(
            description="a warehouse read through an own-login local target reads its schema",
            command=(
                "recall",
                "query",
                "--json",
                "--backend",
                "warehouse",
                "--target",
                "prod_as_me",
                "SELECT 41 + 1 AS answer",
            ),
            environment=_STORE,
            expected_returncode=0,
            expected_stdout_fragments=("42",),
            expected_stderr_fragments=(),
            unexpected_stderr_fragments=("env file",),
        ),
        MissingEnvFileTestCase(
            description="compile of the deployment target still needs its env file",
            command=("compile", "--target", "prod"),
            environment=_STORE,
            expected_returncode=1,
            expected_stdout_fragments=(),
            expected_stderr_fragments=(f"error: {_MISSING_FILE}",),
            unexpected_stderr_fragments=("sqlbuild_local.toml",),
        ),
        MissingEnvFileTestCase(
            description="plan of the deployment target still needs its env file",
            command=("plan", "--target", "prod"),
            environment=_STORE,
            expected_returncode=1,
            expected_stdout_fragments=(),
            expected_stderr_fragments=(f"error: {_MISSING_FILE}",),
            unexpected_stderr_fragments=(),
        ),
        MissingEnvFileTestCase(
            description="build of the deployment target still needs its env file",
            command=("build", "--target", "prod"),
            environment=_STORE,
            expected_returncode=1,
            expected_stdout_fragments=(),
            expected_stderr_fragments=(f"error: {_MISSING_FILE}",),
            unexpected_stderr_fragments=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_deployment_target_env_file_missing_when_running_then_only_store_reads_go_on(
    test_case: MissingEnvFileTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(tmp_path / "orders_shop", extra_toml=DEPLOYMENT_TARGET_TOML)
    _ = (project_dir / "sqlbuild_local.toml").write_text(OWN_LOGIN_LOCAL_TOML, encoding="utf-8")
    built: subprocess.CompletedProcess[bytes] = run_program(
        NATIVE_SQB, project_dir, "build", **_STORE
    )
    assert built.returncode == 0, built.stderr.decode(errors="replace")

    result: subprocess.CompletedProcess[bytes] = run_program(
        NATIVE_SQB, project_dir, *test_case.command, **test_case.environment
    )

    stdout: str = result.stdout.decode(errors="replace")
    stderr: str = result.stderr.decode(errors="replace")
    assert result.returncode == test_case.expected_returncode, stderr
    for fragment in test_case.expected_stdout_fragments:
        assert fragment in stdout, stdout
    for fragment in test_case.expected_stderr_fragments:
        assert fragment in stderr, stderr
    for fragment in test_case.unexpected_stderr_fragments:
        assert fragment not in stderr, stderr


@pytest.mark.parametrize(
    "test_case",
    [
        SlowInterpreterExitTestCase(
            description="a successful compile exits 0 while delivery to the store still retries",
            orders_model=ORDERS_MODEL,
            expected_exit_code=0,
            expected_last_line=(
                "sqb compile completed successfully; only its Recall history is affected."
            ),
        ),
        SlowInterpreterExitTestCase(
            description="a failing compile keeps its own exit code while delivery still retries",
            orders_model='MODEL (description "One row per order");\n\nSELECT order_id FROM (\n',
            expected_exit_code=1,
            expected_last_line="sqb compile failed with exit code 1.",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unreachable_store_when_the_interpreter_exits_slowly_then_the_status_is_kept(
    test_case: SlowInterpreterExitTestCase, tmp_path: Path
) -> None:
    site_dir: Path = slow_exit_site(tmp_path / "site")

    with unanswered_store_port() as port:
        project_dir: Path = write_project(
            tmp_path / "orders_shop", extra_toml=UNANSWERED_STORE_TOML.format(port=port)
        )
        _ = (project_dir / "sql/models/orders.sql").write_text(
            test_case.orders_model, encoding="utf-8"
        )
        compiled: subprocess.CompletedProcess[bytes] = run(
            project_dir, "compile", PYTHONPATH=str(site_dir)
        )

    stderr: str = compiled.stderr.decode(errors="replace")
    assert (compiled.returncode, stderr.rstrip().splitlines()[-1]) == (
        test_case.expected_exit_code,
        test_case.expected_last_line,
    ), stderr
    assert len(INCOMPLETE_HISTORY.findall(stderr)) == 1, stderr
    assert (site_dir / "exit-hooks-ran").is_file()
