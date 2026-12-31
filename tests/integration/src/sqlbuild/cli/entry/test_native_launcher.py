import json
import shutil
import sys
from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.cli.entry._test_types import (
    EditedProjectTestCase,
    HandoffTestCase,
    JsonReuseTestCase,
    PythonStartsTestCase,
    ReuseFileMutationTestCase,
    SelectorFileTestCase,
    TextReuseTestCase,
)
from tests.integration.src.sqlbuild.cli.entry.helpers import (
    NATIVE_SQB,
    PYTHON_CLI,
    LauncherRun,
    capture_metadata,
    compile_timings,
    compute_log_captures,
    counting_install,
    launch_records,
    python_starts,
    rewrite_model_preserving_mtime,
    run,
    run_with_full_output,
    startup_install,
    without_compile_timings,
    without_seconds,
    write_linked_project,
    write_project,
)


@pytest.mark.parametrize(
    "test_case",
    [
        HandoffTestCase(description="version", args=("--version",), expected_exit_code=0),
        HandoffTestCase(description="help", args=("--help",), expected_exit_code=0),
        HandoffTestCase(
            description="unknown command", args=("not-a-command",), expected_exit_code=2
        ),
        HandoffTestCase(
            description="compile outside a project",
            args=("compile", "--json"),
            expected_exit_code=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_any_invocation_when_running_native_sqb_then_streams_and_exit_match_python(
    test_case: HandoffTestCase, tmp_path: Path
) -> None:
    native: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=tmp_path)
    python: LauncherRun = run(PYTHON_CLI, args=test_case.args, cwd=tmp_path)

    assert native == python
    assert native[0] == test_case.expected_exit_code


@pytest.mark.parametrize(
    "test_case",
    [
        TextReuseTestCase(
            description="text report",
            args=("compile",),
            expected_notice=b"Inputs unchanged; reused the previous compile (s)\n",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_unchanged_project_when_compiling_again_then_sqb_replays_without_python(
    test_case: TextReuseTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(tmp_path / "project")
    _ = run(NATIVE_SQB, args=test_case.args, cwd=project_dir)
    records: dict[Path, int] = launch_records(project_dir)
    captures: set[Path] = compute_log_captures(project_dir)

    served: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project_dir)
    (served_capture,) = compute_log_captures(project_dir) - captures
    python_hit: LauncherRun = run(PYTHON_CLI, args=test_case.args, cwd=project_dir)

    assert len(records) == 1
    assert launch_records(project_dir) == records, "a Python hit rewrites its launch record"
    assert served[0] == python_hit[0] == 0
    assert served[1] == python_hit[1]
    assert without_seconds(served[2]) == without_seconds(python_hit[2])
    assert without_seconds(served[2]).startswith(test_case.expected_notice)
    assert (served_capture / "stdout.log").read_bytes() == served[1]
    assert (served_capture / "stderr.log").read_bytes() == served[2]
    assert capture_metadata(served_capture) | {"started_at": None, "completed_at": None} == {
        **capture_metadata(served_capture),
        "started_at": None,
        "completed_at": None,
        "command": "compile",
        "exit_code": 0,
        "project_dir": str(project_dir.resolve()),
        "stdout_bytes": len(served[1]),
        "stderr_bytes": len(served[2]),
        "diagnostics_bytes": 0,
        "target": None,
        "run_id": None,
    }


@pytest.mark.parametrize(
    "test_case",
    [JsonReuseTestCase(description="json report", args=("compile", "--json"), expected_hits=1)],
    ids=lambda case: case.description,
)
def test_given_unchanged_project_when_compiling_json_again_then_sqb_reports_a_reuse_hit(
    test_case: JsonReuseTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(tmp_path / "project")
    _ = run(NATIVE_SQB, args=test_case.args, cwd=project_dir)
    records: dict[Path, int] = launch_records(project_dir)

    served: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project_dir)
    python_hit: LauncherRun = run(PYTHON_CLI, args=test_case.args, cwd=project_dir)

    assert launch_records(project_dir) == records
    assert compile_timings(served[1])["project_reuse_hits"] == test_case.expected_hits
    assert compile_timings(served[1]).keys() == compile_timings(python_hit[1]).keys()
    assert served[1].replace(b" ", b"").count(b'_ms":') == python_hit[1].replace(b" ", b"").count(
        b'_ms":'
    )


@pytest.mark.parametrize(
    "test_case",
    [
        EditedProjectTestCase(
            description="added column",
            args=("compile", "--json"),
            old_text="1 AS order_id",
            new_text="2 AS order_id, 3 AS units",
            expected_misses=1,
            expected_fragment="units",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_edited_model_when_compiling_through_sqb_then_python_recompiles_the_change(
    test_case: EditedProjectTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(tmp_path / "project")
    _ = run(NATIVE_SQB, args=test_case.args, cwd=project_dir)
    model: Path = project_dir / "sql" / "models" / "orders.sql"
    _ = model.write_text(
        model.read_text(encoding="utf-8").replace(test_case.old_text, test_case.new_text),
        encoding="utf-8",
    )

    edited: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project_dir)

    assert edited[0] == 0
    assert compile_timings(edited[1])["project_reuse_misses"] == test_case.expected_misses
    assert test_case.expected_fragment in edited[1].decode()


@pytest.mark.parametrize(
    "test_case",
    [
        EditedProjectTestCase(
            description="orders export",
            args=("compile", "--json"),
            old_text="CAST(1",
            new_text="CAST(2",
            expected_misses=1,
            expected_fragment="order_id",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_python_nodes_when_compiling_then_sqb_skips_execution_identities(
    test_case: EditedProjectTestCase, tmp_path: Path
) -> None:
    project: Path = shutil.copytree(
        "benchmarks/duckshop/edge_cases/python_identity_reach", tmp_path / "project"
    )
    marker: Path = tmp_path / "identities.log"
    imported: Path = tmp_path / "provider.log"
    provider: Path = project / "python/providers/dispatch.py"
    with provider.open("a", encoding="utf-8") as stream:
        _ = stream.write(f"\nfrom pathlib import Path\nPath({str(imported)!r}).touch()\n")
    sink: Path = project / "python/event_sinks/orders.py"
    with sink.open("a", encoding="utf-8") as stream:
        _ = stream.write(
            "\nfrom pathlib import Path\n"
            "import sqlbuild.compiler.python_nodes.main.identity as identities\n"
            "original = identities.python_identity\n"
            "def observed(**kwargs):\n"
            f"    Path({str(marker)!r}).touch()\n"
            "    return original(**kwargs)\n"
            "identities.python_identity = observed\n"
        )
    cold: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project)
    assert cold[0] == 0 and not marker.exists() and imported.exists()
    imported.unlink()
    model: Path = project / "sql/models/orders.sql"
    _ = model.write_text(
        model.read_text(encoding="utf-8").replace(test_case.old_text, test_case.new_text),
        encoding="utf-8",
    )

    edited: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project)

    assert edited[0] == 0 and not marker.exists() and not imported.exists()
    assert compile_timings(edited[1])["project_reuse_misses"] == test_case.expected_misses
    assert test_case.expected_fragment in edited[1].decode()
    full: LauncherRun = run(NATIVE_SQB, args=(*test_case.args, "--no-cache"), cwd=project)
    assert full[0] == 0 and not marker.exists() and imported.exists()
    assert without_compile_timings(edited[1]) == without_compile_timings(full[1])
    imported.unlink()
    _ = provider.write_text(
        provider.read_text(encoding="utf-8").replace('"confirmations"', '"recall_writer"'),
        encoding="utf-8",
    )
    _ = model.write_text(
        model.read_text(encoding="utf-8").replace(test_case.new_text, test_case.old_text),
        encoding="utf-8",
    )
    changed: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project)
    assert changed[0] != 0 and imported.exists()
    assert b"recall_writer" in changed[1]


@pytest.mark.parametrize(
    "test_case",
    [HandoffTestCase(description="changed export", args=("build",), expected_exit_code=0)],
    ids=lambda case: case.description,
)
def test_given_edited_asset_when_compiled_then_plan_and_build_track_its_new_version(
    test_case: HandoffTestCase, tmp_path: Path
) -> None:
    project: Path = shutil.copytree(
        "benchmarks/duckshop/edge_cases/python_identity_reach", tmp_path / "project"
    )
    first: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project)
    assert first[0] == test_case.expected_exit_code, first
    asset: Path = project / "python/nodes/exports/orders_export/asset.py"
    exported: Path = tmp_path / "export.txt"
    _ = asset.write_text(
        asset.read_text(encoding="utf-8").replace(
            "    return ctx.result(",
            "    from pathlib import Path\n"
            f"    Path({str(exported)!r}).write_text(export_format())\n"
            "    return ctx.result(",
        ),
        encoding="utf-8",
    )
    compiled: LauncherRun = run(NATIVE_SQB, args=("compile", "--json"), cwd=project)
    assert compiled[0] == 0, compiled
    plan: LauncherRun = run(NATIVE_SQB, args=("plan", "--json"), cwd=project)
    assert plan[0] == 0, plan
    assert json.loads(plan[1])["python_nodes"][0]["identity_status"] == "changed"
    assert not exported.exists()

    rebuilt: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project)

    assert rebuilt[0] == test_case.expected_exit_code, rebuilt
    assert exported.read_text() == "parquet"
    after: LauncherRun = run(NATIVE_SQB, args=("plan", "--json"), cwd=project)
    assert after[0] == 0, after
    assert json.loads(after[1])["python_nodes"][0]["identity_status"] == "unchanged"


@pytest.mark.skipif(sys.platform == "win32", reason="the logging handoff is a POSIX shell script")
@pytest.mark.parametrize(
    "test_case",
    [
        PythonStartsTestCase(
            description="a run sink starts listening to invocations",
            args=("compile", "--json"),
            expected_python_starts=(1, 1, 2),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_run_sink_when_it_switches_to_invocations_then_warm_hits_deliver_both_events(
    test_case: PythonStartsTestCase, tmp_path: Path
) -> None:
    project: Path = shutil.copytree(
        "benchmarks/duckshop/edge_cases/python_identity_reach", tmp_path / "project"
    )
    marker: Path = tmp_path / "python-starts.log"
    program: Path = counting_install(tmp_path / "bin", marker)
    sink: Path = project / "python/event_sinks/orders.py"
    first: LauncherRun = run(program, args=test_case.args, cwd=project)
    after_first: int = python_starts(marker)
    served: LauncherRun = run(program, args=test_case.args, cwd=project)
    after_served: int = python_starts(marker)
    _ = sink.write_text(
        sink.read_text(encoding="utf-8").replace('"run"', '"invocation"'), encoding="utf-8"
    )

    edited: LauncherRun = run(program, args=test_case.args, cwd=project)

    assert (first[0], served[0], edited[0]) == (0, 0, 0)
    assert (after_first, after_served, python_starts(marker)) == test_case.expected_python_starts
    log: Path = project / "logs/orders.log"
    events: list[str] = ["invocation_started", "invocation_completed"]
    assert log.read_text(encoding="utf-8").splitlines() == events
    warm: LauncherRun = run(program, args=test_case.args, cwd=project)
    assert warm[0] == 0 and compile_timings(warm[1])["project_reuse_hits"] == 1
    assert log.read_text(encoding="utf-8").splitlines() == events * 2
    _ = shutil.copy(
        project / "variants/duplicate_ledger.py.in", project / "python/providers/backup.py"
    )
    duplicate: LauncherRun = run(program, args=test_case.args, cwd=project)
    assert duplicate[0] != 0
    assert log.read_text(encoding="utf-8").splitlines() == events * 2


@pytest.mark.parametrize(
    "test_case",
    [JsonReuseTestCase(description="run sink setup", args=("compile", "--json"), expected_hits=1)],
    ids=lambda case: case.description,
)
def test_given_run_sink_with_setup_when_reusing_compile_then_provider_lifecycle_still_runs(
    test_case: JsonReuseTestCase, tmp_path: Path
) -> None:
    project: Path = shutil.copytree(
        "benchmarks/duckshop/edge_cases/python_identity_reach", tmp_path / "project"
    )
    _ = shutil.copy(
        project / "variants/ledger_with_setup.py.in", project / "python/providers/ledger.py"
    )
    first: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project)

    warm: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project)

    assert first[0] == warm[0] == 0
    assert compile_timings(warm[1])["project_reuse_hits"] == test_case.expected_hits
    log: Path = project / "logs/orders.log"
    assert log.read_text(encoding="utf-8").splitlines() == ["setup", "teardown"] * 2


@pytest.mark.parametrize(
    "test_case",
    [SelectorFileTestCase(description="orders", selectors="orders\n", expected_records=0)],
    ids=lambda case: case.description,
)
def test_given_selector_file_when_compiling_through_sqb_then_no_launch_record_is_left(
    test_case: SelectorFileTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(tmp_path / "project")
    selectors: Path = tmp_path / "selectors.txt"
    _ = selectors.write_text(test_case.selectors, encoding="utf-8")
    args: tuple[str, ...] = ("compile", "--select-file", str(selectors))

    first: LauncherRun = run(NATIVE_SQB, args=args, cwd=project_dir)
    second: LauncherRun = run(NATIVE_SQB, args=args, cwd=project_dir)

    assert first[0] == second[0] == 0
    assert len(launch_records(project_dir)) == test_case.expected_records


@pytest.mark.skipif(sys.platform == "win32", reason="the logging handoff is a POSIX shell script")
@pytest.mark.parametrize(
    "test_case",
    [
        PythonStartsTestCase(
            description="text compile",
            args=("compile",),
            expected_python_starts=(1, 1, 2),
        ),
        PythonStartsTestCase(
            description="json compile",
            args=("compile", "--json"),
            expected_python_starts=(1, 1, 2),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unchanged_project_when_sqb_serves_the_hit_then_python_never_starts(
    test_case: PythonStartsTestCase, tmp_path: Path
) -> None:
    project_dir: Path = write_project(tmp_path / "project")
    marker: Path = tmp_path / "python-starts.log"
    program: Path = counting_install(tmp_path / "bin", marker)

    first: LauncherRun = run(program, args=test_case.args, cwd=project_dir)
    after_first: int = python_starts(marker)
    served: LauncherRun = run(program, args=test_case.args, cwd=project_dir)
    after_served: int = python_starts(marker)
    model: Path = project_dir / "sql" / "models" / "orders.sql"
    _ = model.write_text(
        model.read_text(encoding="utf-8").replace("1 AS order_id", "2 AS order_id"),
        encoding="utf-8",
    )
    edited: LauncherRun = run(program, args=test_case.args, cwd=project_dir)

    assert (first[0], served[0], edited[0]) == (0, 0, 0)
    assert without_seconds(served[2]).startswith(b"Inputs unchanged; reused the previous compile")
    assert (after_first, after_served, python_starts(marker)) == test_case.expected_python_starts


@pytest.mark.skipif(sys.platform == "win32", reason="file-link fixture requires POSIX symlinks")
@pytest.mark.parametrize(
    "test_case",
    [
        ReuseFileMutationTestCase(
            "equal-length model rewrite preserving mtime", write_project, 1, "2 AS order_id"
        ),
        ReuseFileMutationTestCase(
            "linked model target rewrite preserving mtime", write_linked_project, 1, "2 AS order_id"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cached_model_when_same_size_input_changes_then_replay_matches_fresh_compile(
    test_case: ReuseFileMutationTestCase,
    tmp_path: Path,
) -> None:
    project: Path = test_case.prepare(tmp_path / "project")
    args: tuple[str, ...] = ("compile", "--json")
    first: LauncherRun = run(NATIVE_SQB, args=args, cwd=project)
    assert first[0] == 0, first[2]
    warm: LauncherRun = run(NATIVE_SQB, args=args, cwd=project)
    assert warm[0] == 0, warm[2]
    assert compile_timings(warm[1])["project_reuse_hits"] == 1
    rewrite_model_preserving_mtime(project)
    edited: LauncherRun = run(NATIVE_SQB, args=args, cwd=project)
    fresh: LauncherRun = run(PYTHON_CLI, args=(*args, "--no-cache"), cwd=project)
    assert edited[0] == fresh[0] == 0
    assert compile_timings(edited[1])["project_reuse_misses"] == test_case.expected_misses
    assert test_case.expected_fragment.encode() in edited[1]
    assert without_compile_timings(edited[1]) == without_compile_timings(fresh[1])


@pytest.mark.skipif(sys.platform != "linux", reason="requires /dev/full")
@pytest.mark.parametrize(
    "test_case",
    [HandoffTestCase("failed replay output", ("compile", "--json"), 1)],
    ids=lambda case: case.description,
)
def test_given_cached_compile_when_output_write_fails_then_replay_returns_failure(
    test_case: HandoffTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = write_project(tmp_path / "project")
    first: LauncherRun = run(NATIVE_SQB, args=test_case.args, cwd=project_dir)
    assert first[0] == 0
    assert launch_records(project_dir)
    captures: set[Path] = compute_log_captures(project_dir)
    failed: LauncherRun = run_with_full_output(NATIVE_SQB, args=test_case.args, cwd=project_dir)
    assert failed[0] == test_case.expected_exit_code
    (capture,) = compute_log_captures(project_dir) - captures
    assert capture_metadata(capture)["exit_code"] == test_case.expected_exit_code


@pytest.mark.skipif(sys.platform == "win32", reason="isolated install uses POSIX scripts")
@pytest.mark.parametrize(
    "test_case",
    [
        EditedProjectTestCase(
            "startup search path edit", ("compile", "--json"), "1", "2", 1, "2 AS order_id"
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cached_compile_when_startup_search_path_changes_then_new_helper_is_compiled(
    test_case: EditedProjectTestCase,
    tmp_path: Path,
) -> None:
    program, startup, new_helpers = startup_install(tmp_path / "environment")
    project_dir: Path = write_project(tmp_path / "project")
    (project_dir / "sql" / "models" / "_macros" / "python").mkdir(parents=True)
    _ = (project_dir / "sql" / "models" / "_macros" / "python" / "orders.py").write_text(
        'import catalog_helper\n\ndef order_value() -> str:\n    """The order value."""\n    return catalog_helper.SQL\n',
        encoding="utf-8",
    )
    model: Path = project_dir / "sql" / "models" / "orders.sql"
    _ = model.write_text(
        model.read_text().replace("1 AS order_id", "@py.order_value() AS order_id")
    )
    first: LauncherRun = run(program, args=test_case.args, cwd=project_dir)
    assert first[0] == 0, first[2]
    assert launch_records(project_dir)
    _ = run(program, args=test_case.args, cwd=project_dir)
    warm: LauncherRun = run(program, args=test_case.args, cwd=project_dir)
    assert compile_timings(warm[1])["project_reuse_hits"] == 1
    _ = startup.write_text(str(new_helpers) + "\n", encoding="utf-8")
    edited: LauncherRun = run(program, args=test_case.args, cwd=project_dir)
    assert edited[0] == 0, edited[2]
    assert compile_timings(edited[1])["project_reuse_misses"] == test_case.expected_misses
    assert (
        test_case.expected_fragment
        in (project_dir / "target" / "compiled" / "sql" / "models" / "orders.sql").read_text()
    )
