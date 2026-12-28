"""Real CLI coverage for the compiled SQL a compile writes when Rules or other checks fail."""

from __future__ import annotations

import json
import shutil
from pathlib import Path

import pytest

from sqlbuild._native import COMPILE_REUSE_DISABLE_ENV_VAR, DELTA_COMPILE_VERIFY_ENV_VAR
from sqlbuild._native import run_cli as main
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    ErrorCompileEditsTestCase,
    FailedCompileArtifactsTestCase,
    FailingFixCompileTestCase,
    RuleFailureArtifactsTestCase,
    RuleFailureManifestTestCase,
    RuleFailureSequenceTestCase,
    RuleFailureStaleArtifactTestCase,
    StoppedErrorWriteTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    artifact_tree,
    changed_artifacts,
    open_orders_model,
    write_project_files,
)

_PROJECT: str = (
    'name = "shop"\n'
    'adapter = "duckdb"\n'
    'default_target = "dev"\n\n'
    "[connections.local]\n"
    'database = "shop.duckdb"\n\n'
    "[targets.dev]\n"
    'connection = "local"\n'
    'schema = "dev"\n\n'
    "[rules]\n"
    'select = ["SQLCLEAN028"]\n'
)
_ORDERS: str = (
    'MODEL (\n  description "One row per order",\n  materialized table,\n);\n\n'
    "SELECT 1 AS order_id, 'open' AS status\n"
)
_CUSTOMERS: str = (
    'MODEL (\n  description "One row per customer",\n  materialized table,\n);\n\n'
    "SELECT 1 AS customer_id\n"
)
_ORDERS_SQL: bytes = b"SELECT 1 AS order_id, 'open' AS status\n"
_PASSING: str = 'SELECT o.order_id, o.status FROM __ref("orders") AS o'
_FAILING: str = 'SELECT o.order_id, status FROM __ref("orders") AS o'
_FAILED_OPEN_ORDERS: bytes = (
    b"-- sqb: compile failed for this model; not buildable\n"
    b"-- SQLCLEAN028 at sql/models/open_orders.sql:6:20: "
    b"Single-relation query mixes qualified and unqualified columns\n"
    b'SELECT o.order_id, status FROM __ref("orders") AS o\n'
)
_PASSING_OPEN_ORDERS: bytes = b'SELECT o.order_id, o.status FROM __ref("orders") AS o\n'
_REUSED_LINE: str = "reused the previous compile"
_FAILED_HEADER: str = "-- sqb: compile failed for this model; not buildable"
_VERIFIED_LINE: str = "delta compile verified"
_AFTER_ERRORS_LINE: str = "Full compile: the previous compile reported errors"


_TOTALS: str = (
    'MODEL (\n  description "Order totals",\n  materialized table,\n);\n\n'
    'SELECT o.order_id, o.order_id * 10 AS total FROM __ref("orders") AS o\n'
)
_TOTALS_TEST: str = (
    'TEST (name "order_totals_case");\n'
    "WITH\n"
    "__ref__orders AS (SELECT 1 AS order_id, 'open' AS status),\n"
    "__expected__order_totals AS (SELECT 1 AS order_id, 10 AS total)\n"
    "SELECT 1\n"
)
_LARGE_FUNCTION: str = (
    "FUNCTION (description 'Whether a total is large.',\n"
    "  arguments (total INTEGER),\n"
    "  returns BOOLEAN\n"
    ");\n\n"
    "total > 100"
)
_TOTALS_AUDIT: str = (
    'AUDIT ();\n\nSELECT t.order_id FROM __ref("order_totals") AS t '
    'JOIN __ref("orders") AS o ON o.order_id = t.order_id WHERE t.total < 0'
)


@pytest.mark.parametrize(
    "test_case",
    [
        RuleFailureArtifactsTestCase(
            description=(
                "a failing compile writes compiled-failed/ with a header on the failing model "
                "and leaves compiled/ as the last passing compile wrote it"
            ),
            open_orders_sql=_FAILING,
            expected_exit_code=1,
            expected_compiled={
                "sql/models/open_orders.sql": _PASSING_OPEN_ORDERS,
                "sql/models/orders.sql": _ORDERS_SQL,
                "sql/models/retired_orders.sql": _ORDERS_SQL,
            },
            expected_failed={
                "sql/models/open_orders.sql": _FAILED_OPEN_ORDERS,
                "sql/models/orders.sql": _ORDERS_SQL,
            },
            expected_manifest="target/compiled-failed/manifest.json",
            expected_output_fragment=(
                "Failed SQL: target/compiled-failed/sql/models/open_orders.sql\n"
                "  Wrote: target/compiled-failed/\n"
            ),
        ),
        RuleFailureArtifactsTestCase(
            description="a passing compile replaces compiled/ and writes no compiled-failed/",
            open_orders_sql=_PASSING.replace("o.status", "o.status AS order_status"),
            expected_exit_code=0,
            expected_compiled={
                "sql/models/open_orders.sql": _PASSING_OPEN_ORDERS.replace(
                    b"o.status", b"o.status AS order_status"
                ),
                "sql/models/orders.sql": _ORDERS_SQL,
            },
            expected_failed={},
            expected_manifest="target/manifest.json",
            expected_output_fragment="Wrote: target/compiled/\n",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_rule_findings_when_compiling_then_failed_sql_is_written_beside_compiled(
    test_case: RuleFailureArtifactsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_project_files(
        project_dir=tmp_path,
        files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            "sql/models/open_orders.sql": open_orders_model(_PASSING),
            "sql/models/retired_orders.sql": _ORDERS,
        },
    )
    compile_args: list[str] = [
        "--no-color",
        "--project-dir",
        str(tmp_path),
        "compile",
        "--manifest",
    ]
    assert main(compile_args) == 0
    _ = capsys.readouterr()
    assert (tmp_path / "target" / "manifest.json").exists()
    write_project_files(
        project_dir=tmp_path,
        files={"sql/models/open_orders.sql": open_orders_model(test_case.open_orders_sql)},
    )
    (tmp_path / "sql" / "models" / "retired_orders.sql").unlink()

    exit_code: int = main(compile_args)

    output: str = "".join(capsys.readouterr())
    failed: Path = tmp_path / "target" / "compiled-failed"
    assert exit_code == test_case.expected_exit_code, output
    assert test_case.expected_output_fragment in output
    assert artifact_tree(tmp_path / "target" / "compiled") == test_case.expected_compiled
    failed_sql: dict[str, bytes] = artifact_tree(failed)
    _ = failed_sql.pop("manifest.json", None)
    _ = failed_sql.pop("semantic.json", None)
    assert failed_sql == test_case.expected_failed
    assert failed.exists() is bool(test_case.expected_failed)
    assert (tmp_path / "target" / "manifest.json").exists()
    assert (tmp_path / test_case.expected_manifest).exists()
    assert f"Wrote: {test_case.expected_manifest}\n" in output
    assert not (tmp_path / "target" / "compiled-models.txt").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        FailedCompileArtifactsTestCase(
            description="a contract error writes compiled-failed/ with the model's K002 header",
            open_orders_model=(
                'MODEL (\n  description "Open orders",\n  materialized table,\n'
                "  columns (\n    order_id (type VARCHAR),\n    status (type VARCHAR),\n  ),\n);\n\n"
                f"{_PASSING}\n"
            ),
            expected_failed_files=("sql/models/open_orders.sql", "sql/models/orders.sql"),
            expected_failed_head=(_FAILED_HEADER, "-- K002 at sql/models/open_orders.sql:"),
            expected_output_fragments=("  Wrote: target/compiled-failed/\n",),
        ),
        FailedCompileArtifactsTestCase(
            description="an unknown column writes compiled-failed/ with the model's B002 header",
            open_orders_model=open_orders_model(
                'SELECT o.order_id, o.discount FROM __ref("orders") AS o'
            ),
            expected_failed_files=("sql/models/open_orders.sql", "sql/models/orders.sql"),
            expected_failed_head=(_FAILED_HEADER, "-- B002 at sql/models/open_orders.sql:"),
            expected_output_fragments=("  Wrote: target/compiled-failed/\n",),
        ),
        FailedCompileArtifactsTestCase(
            description="an error before the graph builds writes nothing and says so",
            open_orders_model=open_orders_model(
                'SELECT o.order_id, @nope() AS flag FROM __ref("orders") AS o'
            ),
            expected_failed_files=(),
            expected_failed_head=(),
            expected_output_fragments=("error[P014]", "\u2717 Project compiled  nothing written\n"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failing_compile_when_compiling_then_compiled_keeps_the_last_passing_compile(
    test_case: FailedCompileArtifactsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_project_files(
        project_dir=tmp_path,
        files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            "sql/models/open_orders.sql": open_orders_model(_PASSING),
        },
    )
    compile_args: list[str] = ["--no-color", "--project-dir", str(tmp_path), "compile"]
    assert main(compile_args) == 0
    _ = capsys.readouterr()
    passing: dict[str, bytes] = artifact_tree(tmp_path / "target" / "compiled")
    write_project_files(
        project_dir=tmp_path, files={"sql/models/open_orders.sql": test_case.open_orders_model}
    )

    exit_code: int = main(compile_args)

    output: str = "".join(capsys.readouterr())
    failed: dict[str, bytes] = artifact_tree(tmp_path / "target" / "compiled-failed")
    failed_head: list[str] = failed.get("sql/models/open_orders.sql", b"").decode().splitlines()[:2]
    assert exit_code == 1, output
    for fragment in test_case.expected_output_fragments:
        assert fragment in output, output
    assert artifact_tree(tmp_path / "target" / "compiled") == passing
    assert tuple(sorted(failed)) == test_case.expected_failed_files
    assert (
        tuple(
            line[: len(prefix)]
            for line, prefix in zip(failed_head, test_case.expected_failed_head, strict=True)
        )
        == test_case.expected_failed_head
    ), failed_head
    assert failed.get("sql/models/orders.sql", _ORDERS_SQL) == _ORDERS_SQL


@pytest.mark.parametrize(
    "test_case",
    [
        ErrorCompileEditsTestCase(
            description="unknown columns twice, then a fix that renames a column",
            failing_selects=(
                'SELECT o.order_id, o.discount FROM __ref("orders") AS o',
                'SELECT o.order_id, o.rebate FROM __ref("orders") AS o',
            ),
            fixed_select=_PASSING.replace("o.status", "o.status AS order_status"),
            expected_failed_fragment=b"o.rebate",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_error_compile_when_editing_then_a_delta_compiles_and_the_fix_matches_a_full_compile(
    test_case: ErrorCompileEditsTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv(COMPILE_REUSE_DISABLE_ENV_VAR, "0")
    monkeypatch.setenv(DELTA_COMPILE_VERIFY_ENV_VAR, "1")
    files: dict[str, str] = {
        "sqlbuild_project.toml": _PROJECT,
        "sql/models/orders.sql": _ORDERS,
        "sql/models/open_orders.sql": open_orders_model(_PASSING),
    }
    project_dir: Path = tmp_path / "project"
    write_project_files(project_dir=project_dir, files=files)
    compile_args: list[str] = ["--no-color", "--project-dir", str(project_dir), "compile"]
    compiled: Path = project_dir / "target" / "compiled"
    failed: Path = project_dir / "target" / "compiled-failed"

    def compiled_after(open_orders_sql: str, expected_exit_code: int) -> str:
        write_project_files(
            project_dir=project_dir,
            files={"sql/models/open_orders.sql": open_orders_model(open_orders_sql)},
        )
        exit_code: int = main(compile_args)
        stdout, stderr = capsys.readouterr()
        assert exit_code == expected_exit_code, stdout + stderr
        return stderr

    assert main(compile_args) == 0
    _ = capsys.readouterr()
    passing: dict[str, bytes] = artifact_tree(compiled)
    failing_stderr: list[str] = [compiled_after(sql, 1) for sql in test_case.failing_selects]
    failed_after_delta: dict[str, bytes] = artifact_tree(failed)
    _ = compiled_after(test_case.fixed_select, 0)
    reference_dir: Path = tmp_path / "reference"
    write_project_files(
        project_dir=reference_dir,
        files={**files, "sql/models/open_orders.sql": open_orders_model(test_case.fixed_select)},
    )
    assert main(["--project-dir", str(reference_dir), "compile", "--no-cache"]) == 0
    _ = capsys.readouterr()

    assert _VERIFIED_LINE in failing_stderr[-1].splitlines(), failing_stderr[-1]
    assert failing_stderr[-1].count("Full compile:") == 1, failing_stderr[-1]
    assert "Full compile: the delta compile is being verified" in failing_stderr[-1]
    assert failed_after_delta["sql/models/orders.sql"] == _ORDERS_SQL
    assert test_case.expected_failed_fragment in failed_after_delta["sql/models/open_orders.sql"]
    assert artifact_tree(compiled) == artifact_tree(reference_dir / "target" / "compiled")
    assert artifact_tree(compiled) != passing
    assert not failed.exists()


@pytest.mark.parametrize(
    "test_case",
    [
        FailingFixCompileTestCase(
            description="the fix renames a column a downstream model reads",
            failing_select=_FAILING,
            fix_select=_PASSING.replace("o.status", "o.status AS order_status"),
            downstream_model=(
                'MODEL (\n  description "Open status",\n  materialized table,\n);\n\n'
                'SELECT s.order_id, s.status FROM __ref("open_orders") AS s\n'
            ),
            expected_exit_codes=(1, 1),
            expected_failed_fragment=b"order_status",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_error_compile_when_the_next_edit_fails_elsewhere_then_compiled_keeps_the_last_passing_compile(
    test_case: FailingFixCompileTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """An edit that fixes the failing model but breaks a reader leaves the last passing compile."""
    monkeypatch.setenv(COMPILE_REUSE_DISABLE_ENV_VAR, "0")
    write_project_files(
        project_dir=tmp_path,
        files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            "sql/models/open_orders.sql": open_orders_model(_PASSING),
            "sql/models/open_status.sql": test_case.downstream_model,
        },
    )
    compile_args: list[str] = ["--no-color", "--project-dir", str(tmp_path), "compile"]
    assert main(compile_args) == 0
    _ = capsys.readouterr()
    passing: dict[str, bytes] = artifact_tree(tmp_path / "target" / "compiled")
    exit_codes: list[int] = []
    for select in (test_case.failing_select, test_case.fix_select):
        write_project_files(
            project_dir=tmp_path, files={"sql/models/open_orders.sql": open_orders_model(select)}
        )
        exit_codes.append(main(compile_args))

    output: str = "".join(capsys.readouterr())
    assert tuple(exit_codes) == test_case.expected_exit_codes, output
    assert artifact_tree(tmp_path / "target" / "compiled") == passing
    assert (
        test_case.expected_failed_fragment
        in artifact_tree(tmp_path / "target" / "compiled-failed")["sql/models/open_orders.sql"]
    )


@pytest.mark.parametrize(
    "test_case",
    [
        StoppedErrorWriteTestCase(
            description="a directory stands where a new failing model's SQL goes",
            added_model=open_orders_model(_FAILING),
            blocked_output="sql/models/new_orders.sql",
            expected_failed_output="sql/models/open_orders.sql",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_error_compile_when_its_write_stops_then_compiled_keeps_the_last_passing_compile(
    test_case: StoppedErrorWriteTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A write that stops on an error puts the last passing compile back and says nothing of "nothing written"."""
    write_project_files(
        project_dir=tmp_path,
        files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            "sql/models/open_orders.sql": open_orders_model(_PASSING),
        },
    )
    compile_args: list[str] = [
        "--no-color",
        "--project-dir",
        str(tmp_path),
        "compile",
        "--manifest",
    ]
    assert main(compile_args) == 0
    _ = capsys.readouterr()
    compiled: Path = tmp_path / "target" / "compiled"
    passing: dict[str, bytes] = artifact_tree(compiled)
    passing_manifest: bytes | None = artifact_tree(tmp_path / "target").get("manifest.json")
    write_project_files(
        project_dir=tmp_path, files={"sql/models/new_orders.sql": test_case.added_model}
    )
    write_project_files(
        project_dir=compiled, files={f"{test_case.blocked_output}/blocker.txt": "blocked\n"}
    )

    with pytest.raises(IsADirectoryError):
        _ = main(compile_args)

    output: str = "".join(capsys.readouterr())
    assert "nothing written" not in output
    shutil.rmtree(compiled / test_case.blocked_output)
    assert artifact_tree(compiled) == passing
    assert not (tmp_path / "target" / ".compiled-last-pass").exists()
    assert (tmp_path / "target" / "compiled-failed" / test_case.expected_failed_output).exists()
    assert passing_manifest is not None
    assert artifact_tree(tmp_path / "target").get("manifest.json") == passing_manifest
    assert not (tmp_path / "target" / ".manifest-last-pass").exists()


@pytest.mark.parametrize(
    "test_case",
    [
        RuleFailureManifestTestCase(
            description="a compile failing again writes its manifest beside its SQL and none above",
            first_sql=_FAILING,
            expected_first_exit_code=1,
            left_behind={},
            expected_artifacts={
                "compiled_sql_dir": "target/compiled-failed/",
                "manifest": "target/compiled-failed/manifest.json",
                "failed_model_sql": ["target/compiled-failed/sql/models/open_orders.sql"],
            },
        ),
        RuleFailureManifestTestCase(
            description="a failing compile after a passing one keeps the passing manifest",
            first_sql=_PASSING,
            expected_first_exit_code=0,
            left_behind={},
            expected_artifacts={
                "compiled_sql_dir": "target/compiled-failed/",
                "manifest": "target/compiled-failed/manifest.json",
                "failed_model_sql": ["target/compiled-failed/sql/models/open_orders.sql"],
            },
        ),
        RuleFailureManifestTestCase(
            description=(
                "a failing compile after a crash left nothing set aside keeps the passing manifest"
            ),
            first_sql=_PASSING,
            expected_first_exit_code=0,
            left_behind={".manifest-last-pass/interrupted.txt": ""},
            expected_artifacts={
                "compiled_sql_dir": "target/compiled-failed/",
                "manifest": "target/compiled-failed/manifest.json",
                "failed_model_sql": ["target/compiled-failed/sql/models/open_orders.sql"],
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_manifest_requested_when_rules_fail_then_the_failing_manifest_sits_beside_its_sql(
    test_case: RuleFailureManifestTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    target: Path = tmp_path / "target"
    write_project_files(
        project_dir=tmp_path,
        files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": _ORDERS,
            "sql/models/open_orders.sql": open_orders_model(test_case.first_sql),
        },
    )
    compile_args: list[str] = ["--project-dir", str(tmp_path), "compile", "--manifest", "--json"]
    assert main(compile_args) == test_case.expected_first_exit_code
    passing_manifest: bytes | None = artifact_tree(target).get("manifest.json")
    _ = capsys.readouterr()
    write_project_files(project_dir=target, files=test_case.left_behind)
    write_project_files(
        project_dir=tmp_path, files={"sql/models/open_orders.sql": open_orders_model(_FAILING)}
    )

    exit_code: int = main(compile_args)

    payload: dict[str, object] = json.loads(capsys.readouterr().out)
    failing_manifest: dict[str, object] = json.loads(
        (target / "compiled-failed" / "manifest.json").read_text(encoding="utf-8")
    )
    assert exit_code == 1
    assert payload["artifacts"] == test_case.expected_artifacts
    assert artifact_tree(target).get("manifest.json") == passing_manifest
    assert (passing_manifest is not None) is (test_case.expected_first_exit_code == 0)
    assert not (target / ".manifest-last-pass").exists()
    assert "model.shop.open_orders" in json.dumps(failing_manifest["nodes"])
    write_project_files(
        project_dir=tmp_path, files={"sql/models/open_orders.sql": open_orders_model(_PASSING)}
    )
    assert main(compile_args) == 0
    _ = capsys.readouterr()
    assert not (target / "compiled-failed").exists()
    assert (target / "manifest.json").is_file()


@pytest.mark.parametrize(
    "test_case",
    [
        RuleFailureSequenceTestCase(
            description="with the compile cache",
            environment={COMPILE_REUSE_DISABLE_ENV_VAR: "0"},
            extra_args=(),
            expected_rewarm_reused=True,
            expected_minimum_verified_deltas=0,
        ),
        RuleFailureSequenceTestCase(
            description="with each delta compile checked against a full compile",
            environment={COMPILE_REUSE_DISABLE_ENV_VAR: "0", DELTA_COMPILE_VERIFY_ENV_VAR: "1"},
            extra_args=(),
            expected_rewarm_reused=True,
            expected_minimum_verified_deltas=2,
        ),
        RuleFailureSequenceTestCase(
            description="without the compile cache",
            environment={},
            extra_args=("--no-cache",),
            expected_rewarm_reused=False,
            expected_minimum_verified_deltas=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_failing_and_passing_compiles_when_alternating_then_compiled_failed_follows_the_latest(
    test_case: RuleFailureSequenceTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    for name, value in test_case.environment.items():
        monkeypatch.setenv(name, value)
    write_project_files(
        project_dir=tmp_path,
        files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/customers.sql": _CUSTOMERS,
            "sql/models/orders.sql": _ORDERS,
            "sql/models/open_orders.sql": open_orders_model(_PASSING),
        },
    )
    compiled: Path = tmp_path / "target" / "compiled"
    failed: Path = tmp_path / "target" / "compiled-failed"
    compile_args: list[str] = [
        "--no-color",
        "--project-dir",
        str(tmp_path),
        "compile",
        *test_case.extra_args,
    ]
    stderr_lines: list[str] = []

    def compiled_once(expected_exit_code: int) -> str:
        exit_code: int = main(compile_args)
        stdout, stderr = capsys.readouterr()
        assert exit_code == expected_exit_code, stdout + stderr
        stderr_lines.extend(stderr.splitlines())
        return stderr

    def rewarmed(expected_exit_code: int) -> None:
        stderr: str = compiled_once(expected_exit_code)
        assert (_REUSED_LINE in stderr) is test_case.expected_rewarm_reused, stderr

    def edited(files: dict[str, str]) -> None:
        write_project_files(project_dir=tmp_path, files=files)

    compiled_once(0)
    first_pass: dict[str, bytes] = artifact_tree(compiled)
    failing: dict[str, bytes] = {
        "sql/models/customers.sql": b"SELECT 1 AS customer_id\n",
        "sql/models/open_orders.sql": _FAILED_OPEN_ORDERS,
        "sql/models/orders.sql": _ORDERS_SQL,
    }
    assert sorted(first_pass) == [
        "sql/models/customers.sql",
        "sql/models/open_orders.sql",
        "sql/models/orders.sql",
    ]
    assert not failed.exists()

    edited(
        {
            "sql/models/open_orders.sql": open_orders_model(_FAILING),
            "sql/models/new_orders.sql": _ORDERS,
        }
    )
    compiled_once(1)
    assert artifact_tree(compiled) == first_pass
    assert artifact_tree(failed) == {**failing, "sql/models/new_orders.sql": _ORDERS_SQL}

    (tmp_path / "sql" / "models" / "new_orders.sql").unlink()
    compiled_once(1)
    rewarmed(1)
    assert artifact_tree(compiled) == first_pass
    assert artifact_tree(failed) == failing

    edited({"sql/models/open_orders.sql": open_orders_model(_PASSING)})
    compiled_once(0)
    assert not failed.exists()
    assert artifact_tree(compiled) == first_pass

    edited({"sql/models/open_orders.sql": open_orders_model(_FAILING)})
    compiled_once(1)
    assert artifact_tree(failed) == failing
    assert artifact_tree(compiled) == first_pass

    edited({"sql/models/customers.sql": _CUSTOMERS.replace("1 AS", "2 AS")})
    compiled_once(1)
    rewarmed(1)
    assert artifact_tree(failed) == {
        **failing,
        "sql/models/customers.sql": b"SELECT 2 AS customer_id\n",
    }
    assert artifact_tree(compiled) == first_pass

    edited({"sql/models/open_orders.sql": open_orders_model(_PASSING)})
    compiled_once(0)
    rewarmed(0)
    assert not failed.exists()
    assert artifact_tree(compiled) == {
        **first_pass,
        "sql/models/customers.sql": b"SELECT 2 AS customer_id\n",
    }

    edited({"sql/models/customers.sql": _CUSTOMERS})
    compiled_once(0)
    rewarmed(0)
    assert not failed.exists()
    assert artifact_tree(compiled) == first_pass
    assert stderr_lines.count(_VERIFIED_LINE) >= test_case.expected_minimum_verified_deltas


@pytest.mark.parametrize(
    "test_case",
    [
        RuleFailureStaleArtifactTestCase(
            description="with the compile cache",
            environment={COMPILE_REUSE_DISABLE_ENV_VAR: "0"},
            extra_args=(),
            expected_after_failure_fragment="",
        ),
        RuleFailureStaleArtifactTestCase(
            description="with each delta compile checked against a full compile",
            environment={COMPILE_REUSE_DISABLE_ENV_VAR: "0", DELTA_COMPILE_VERIFY_ENV_VAR: "1"},
            extra_args=(),
            expected_after_failure_fragment=_AFTER_ERRORS_LINE,
        ),
        RuleFailureStaleArtifactTestCase(
            description="without the compile cache",
            environment={},
            extra_args=("--no-cache",),
            expected_after_failure_fragment="",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_resources_edited_while_rules_fail_when_the_fix_passes_then_compiled_matches_a_full_compile(
    test_case: RuleFailureStaleArtifactTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    for name, value in test_case.environment.items():
        monkeypatch.setenv(name, value)
    project_dir: Path = tmp_path / "project"
    files: dict[str, str] = {
        "sqlbuild_project.toml": _PROJECT,
        "sql/models/orders.sql": _ORDERS,
        "sql/models/order_totals.sql": _TOTALS,
        "sql/models/open_orders.sql": open_orders_model(_PASSING),
        "tests/unit/test_order_totals.sql": _TOTALS_TEST,
        "sql/functions/sql/is_large.sql": _LARGE_FUNCTION,
        "sql/audits/singular/positive_totals.sql": _TOTALS_AUDIT,
    }
    write_project_files(project_dir=project_dir, files=files)
    compile_args: list[str] = ["--project-dir", str(project_dir), "compile", *test_case.extra_args]
    compiled_dir: Path = project_dir / "target" / "compiled"

    def fixed_after_failing(name: str, edits: dict[str, str]) -> tuple[str, dict[str, bytes]]:
        write_project_files(
            project_dir=project_dir,
            files={**edits, "sql/models/open_orders.sql": open_orders_model(_FAILING)},
        )
        assert main(compile_args) == 1
        _ = capsys.readouterr()
        write_project_files(
            project_dir=project_dir,
            files={"sql/models/open_orders.sql": open_orders_model(_PASSING)},
        )
        exit_code: int = main(compile_args)
        stdout, stderr = capsys.readouterr()
        assert exit_code == 0, stdout + stderr
        reference_dir: Path = tmp_path / name
        files.update(edits)
        write_project_files(project_dir=reference_dir, files=files)
        assert main(["--project-dir", str(reference_dir), "compile", "--no-cache"]) == 0
        _ = capsys.readouterr()
        assert artifact_tree(compiled_dir) == artifact_tree(reference_dir / "target" / "compiled")
        assert not (project_dir / "target" / "compiled-failed").exists()
        return stderr, artifact_tree(compiled_dir)

    assert main(compile_args) == 0
    passing: dict[str, bytes] = artifact_tree(compiled_dir)
    test_edit_stderr, after_test_edit = fixed_after_failing(
        "after_test_edit",
        {
            "tests/unit/test_order_totals.sql": _TOTALS_TEST.replace("10 AS total", "20 AS total"),
            "sql/functions/sql/is_large.sql": _LARGE_FUNCTION.replace("> 100", "> 200"),
        },
    )
    model_edit_stderr, after_model_edit = fixed_after_failing(
        "after_model_edit",
        {
            "sql/models/order_totals.sql": _TOTALS.replace("* 10", "* 20"),
            "sql/audits/singular/positive_totals.sql": _TOTALS_AUDIT.replace("< 0", "<= 0"),
        },
    )

    assert test_case.expected_after_failure_fragment in test_edit_stderr
    assert test_case.expected_after_failure_fragment in model_edit_stderr
    assert changed_artifacts(passing, after_test_edit) == [
        "sql/functions/sql/is_large.sql",
        "tests/order_totals/order_totals_case.sql",
    ]
    assert changed_artifacts(after_test_edit, after_model_edit) == [
        "sql/audits/singular/positive_totals.sql",
        "sql/models/order_totals.sql",
        "tests/order_totals/order_totals_case.sql",
    ]
