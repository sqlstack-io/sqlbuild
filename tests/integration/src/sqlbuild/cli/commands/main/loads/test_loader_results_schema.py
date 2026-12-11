"""Integration tests: where a per-model target schema keeps loader results on an adapter without a default schema."""

from __future__ import annotations

from pathlib import Path

import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.integration.src.sqlbuild.cli.commands.main.loads._test_types import (
    ContextSchemaLoaderTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.loads.helpers import (
    CliRun,
    run_sqb,
    write_loader_project,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ContextSchemaLoaderTestCase(
            description="a loader under a per-model schema needs a loader schema",
            target_lines='schema = "${CTX:model.schema}"\ndefault_schema = "ops"\n',
            adapter_default_schema=None,
            expected_exit=1,
            expected_fragment=(
                "error[S105]: Target 'dev' keeps each model's own schema, so it has no schema "
                "for the results of loaders"
            ),
        ),
        ContextSchemaLoaderTestCase(
            description="a loader schema gives the loader's results a place",
            target_lines=(
                'schema = "${CTX:model.schema}"\ndefault_schema = "ops"\nloader_schema = "raw"\n'
            ),
            adapter_default_schema=None,
            expected_exit=0,
            expected_fragment="Project compile  OK",
        ),
        ContextSchemaLoaderTestCase(
            description="an adapter's default schema keeps the loader's results",
            target_lines='schema = "${CTX:model.schema}"\n',
            adapter_default_schema="main",
            expected_exit=0,
            expected_fragment="Project compile  OK",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_per_model_schema_without_adapter_default_when_compiling_then_loaders_need_a_schema(
    test_case: ContextSchemaLoaderTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setattr(
        DuckDbAdapter, "default_schema", lambda self: test_case.adapter_default_schema
    )
    project_dir: Path = write_loader_project(root=tmp_path, target_lines=test_case.target_lines)

    run: CliRun = run_sqb(project_dir=project_dir, args=("compile",), capsys=capsys)

    assert run.exit_code == test_case.expected_exit, run.output
    assert test_case.expected_fragment in run.output, run.output
