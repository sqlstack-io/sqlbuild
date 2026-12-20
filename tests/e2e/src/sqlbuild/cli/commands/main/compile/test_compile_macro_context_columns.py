"""Macros read declared source and model columns with ctx.columns, and recompile when they change."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from sqlbuild._native import DELTA_COMPILE_DISABLE_ENV_VAR
from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    MacroColumnsEditTestCase,
    MacroColumnsReadTestCase,
    MacroColumnsRefusalTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    MacroCallStoreRun,
    compiled_text,
    edited_macro_columns_compile,
    prepare_macro_columns_project,
    run_reuse_text_compile,
    stored_macro_columns_compile,
    write_macro_columns_probe,
)

_STAGED_TYPE_EDIT: tuple[tuple[str, str], ...] = (
    ("    order_id (type INTEGER),", "    order_id (type BIGINT),"),
    ("SELECT order_id, amount", "SELECT order_id::BIGINT AS order_id, amount"),
)
_READER_BODY_EDIT: tuple[tuple[str, str], ...] = (
    ("SELECT @py.model_column_list", "-- Cast to the staged types.\nSELECT @py.model_column_list"),
)
_REGIONS_READ_EDIT: tuple[tuple[str, str], ...] = (
    ("source_column_list('raw_orders')", "source_column_list('raw_regions')"),
)
_UNREAD_COLUMNS_EDIT: tuple[tuple[str, str], ...] = (
    ("(n (type INTEGER))", '(n (type INTEGER, description "A number"))'),
)
_DELTA_OFF: tuple[tuple[str, str], ...] = ((DELTA_COMPILE_DISABLE_ENV_VAR, "1"),)
_STAGED_SQL: str = (
    "CAST(amount_usd AS DECIMAL(18,2)) AS amount_usd, CAST(order_id AS {}) AS order_id\n"
)
_CALL_HELP: str = "columns() takes one keyword argument, source='<name>' or ref='<model>'"


@pytest.mark.parametrize(
    "test_case",
    [
        MacroColumnsReadTestCase(
            description="source_columns_from_its_yaml",
            expected_model="order_columns.sql",
            expected_sql="SELECT order_id, amount, currency_code, amount_usd\n",
        ),
        MacroColumnsReadTestCase(
            description="model_schema_columns_then_header_columns",
            expected_model="staged_columns.sql",
            expected_sql=(
                "SELECT CAST(currency_code AS VARCHAR) AS currency_code, "
                "CAST(amount AS DECIMAL(18,2)) AS amount, "
                "CAST(amount_usd AS DECIMAL(18,2)) AS amount_usd, "
                "CAST(order_id AS INTEGER) AS order_id\n"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_columns_when_macros_read_them_then_they_get_name_type_pairs_in_order(
    test_case: MacroColumnsReadTestCase, tmp_path: Path
) -> None:
    """A source returns its YAML columns; a model returns its schema's columns, then its header's."""
    run: MacroCallStoreRun = stored_macro_columns_compile(tmp_path=tmp_path)[1]

    assert run.incremental.returncode == 0, run.incremental.report + run.incremental.stderr
    assert run.matches
    assert test_case.expected_sql in compiled_text(
        run=run.incremental, suffix=test_case.expected_model
    )
    assert run.logged_calls == 3


@pytest.mark.parametrize(
    "test_case",
    [
        MacroColumnsEditTestCase(
            description="source_gains_a_column",
            earlier_edits=(),
            relative_path="sql/sources/raw.yml",
            replacements=(
                (
                    "      - name: amount_usd\n        type: DECIMAL(18, 2)\n",
                    "      - name: amount_usd\n        type: DECIMAL(18, 2)\n"
                    "      - name: note\n        type: VARCHAR\n",
                ),
            ),
            env=(),
            expected_model="order_columns.sql",
            expected_sql="SELECT order_id, amount, currency_code, amount_usd, note\n",
            expected_stderr_line="Full compile: sql/sources/raw.yml changed",
            expected_logged_calls=3,
        ),
        MacroColumnsEditTestCase(
            description="read_model_header_changes_in_a_delta_compile",
            earlier_edits=(),
            relative_path="sql/models/stg_orders.sql",
            replacements=_STAGED_TYPE_EDIT,
            env=(),
            expected_model="staged_columns.sql",
            expected_sql=_STAGED_SQL.format("BIGINT"),
            expected_stderr_line=(
                "Full compile: model stg_orders changed the columns it declares, which a macro reads"
            ),
            expected_logged_calls=2,
        ),
        MacroColumnsEditTestCase(
            description="read_model_header_changes_with_delta_compiles_off",
            earlier_edits=(),
            relative_path="sql/models/stg_orders.sql",
            replacements=_STAGED_TYPE_EDIT,
            env=_DELTA_OFF,
            expected_model="staged_columns.sql",
            expected_sql=_STAGED_SQL.format("BIGINT"),
            expected_stderr_line="Full compile: delta compiles are off",
            expected_logged_calls=2,
        ),
        MacroColumnsEditTestCase(
            description="unread_model_columns_change_in_a_delta_compile",
            earlier_edits=(),
            relative_path="sql/models/plain_numbers.sql",
            replacements=_UNREAD_COLUMNS_EDIT,
            env=(),
            expected_model="staged_columns.sql",
            expected_sql=_STAGED_SQL.format("INTEGER"),
            expected_stderr_line="Compiled 1 changed file(s) against the previous compile",
            expected_logged_calls=0,
        ),
        MacroColumnsEditTestCase(
            description="unread_model_columns_change_with_delta_compiles_off",
            earlier_edits=(),
            relative_path="sql/models/plain_numbers.sql",
            replacements=_UNREAD_COLUMNS_EDIT,
            env=_DELTA_OFF,
            expected_model="staged_columns.sql",
            expected_sql=_STAGED_SQL.format("INTEGER"),
            expected_stderr_line="Full compile: delta compiles are off",
            expected_logged_calls=2,
        ),
        MacroColumnsEditTestCase(
            description="model_reader_body_edit_in_a_delta_compile",
            earlier_edits=(),
            relative_path="sql/models/staged_columns.sql",
            replacements=_READER_BODY_EDIT,
            env=(),
            expected_model="staged_columns.sql",
            expected_sql=_STAGED_SQL.format("INTEGER"),
            expected_stderr_line="Compiled 1 changed file(s) against the previous compile",
            expected_logged_calls=1,
        ),
        MacroColumnsEditTestCase(
            description="model_reader_body_edit_after_an_unread_delta_compile",
            earlier_edits=(("sql/models/plain_numbers.sql", _UNREAD_COLUMNS_EDIT),),
            relative_path="sql/models/staged_columns.sql",
            replacements=_READER_BODY_EDIT,
            env=(),
            expected_model="staged_columns.sql",
            expected_sql=_STAGED_SQL.format("INTEGER"),
            expected_stderr_line="Compiled 1 changed file(s) against the previous compile",
            expected_logged_calls=1,
        ),
        MacroColumnsEditTestCase(
            description="read_model_header_changes_after_an_unread_delta_compile",
            earlier_edits=(("sql/models/plain_numbers.sql", _UNREAD_COLUMNS_EDIT),),
            relative_path="sql/models/stg_orders.sql",
            replacements=_STAGED_TYPE_EDIT,
            env=(),
            expected_model="staged_columns.sql",
            expected_sql=_STAGED_SQL.format("BIGINT"),
            expected_stderr_line=(
                "Full compile: model stg_orders changed the columns it declares, which a macro reads"
            ),
            expected_logged_calls=2,
        ),
        MacroColumnsEditTestCase(
            description="source_reader_body_edit_after_it_reads_an_unselected_source",
            earlier_edits=(("sql/models/order_columns.sql", _REGIONS_READ_EDIT),),
            relative_path="sql/models/order_columns.sql",
            replacements=(
                (
                    "SELECT @py.source_column_list",
                    "-- Every region column.\nSELECT @py.source_column_list",
                ),
            ),
            env=(),
            expected_model="order_columns.sql",
            expected_sql="SELECT region\n",
            expected_stderr_line="Compiled 1 changed file(s) against the previous compile",
            expected_logged_calls=1,
        ),
        MacroColumnsEditTestCase(
            description="reader_starts_reading_an_unread_source_in_a_delta_compile",
            earlier_edits=(),
            relative_path="sql/models/order_columns.sql",
            replacements=_REGIONS_READ_EDIT,
            env=(),
            expected_model="order_columns.sql",
            expected_sql="SELECT region\n",
            expected_stderr_line=(
                "Full compile: a macro read the declared columns of source raw_regions, "
                "which the edit does not recompile"
            ),
            expected_logged_calls=3,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_stored_compile_when_declarations_change_then_only_their_readers_see_new_columns(
    test_case: MacroColumnsEditTestCase, tmp_path: Path
) -> None:
    """A read declaration recompiles its readers; an unread one leaves stored macro results reused."""
    project_dir: Path
    stored: MacroCallStoreRun
    project_dir, stored = stored_macro_columns_compile(tmp_path=tmp_path, env=test_case.env)
    assert stored.incremental.returncode == 0, stored.incremental.stderr
    for relative_path, replacements in test_case.earlier_edits:
        earlier: MacroCallStoreRun = edited_macro_columns_compile(
            tmp_path=tmp_path, edit=(relative_path, replacements), env=test_case.env
        )
        assert earlier.incremental.returncode == 0, earlier.incremental.stderr

    run: MacroCallStoreRun = edited_macro_columns_compile(
        tmp_path=tmp_path,
        edit=(test_case.relative_path, test_case.replacements),
        env=test_case.env,
    )

    assert run.incremental.returncode == 0, run.incremental.report + run.incremental.stderr
    assert run.matches
    assert test_case.expected_sql in compiled_text(
        run=run.incremental, suffix=test_case.expected_model
    )
    assert test_case.expected_stderr_line in run.incremental.stderr, run.incremental.stderr
    assert run.logged_calls == test_case.expected_logged_calls


@pytest.mark.parametrize(
    "test_case",
    [
        MacroColumnsRefusalTestCase(
            description="source_without_columns",
            call="ctx.columns(source='raw_bare')",
            expected_lines=(
                "error[P029]: ctx.columns in '",
                "probe.sql': source 'raw_bare' declares no columns",
                "= help: run `sqb contract generate --from <target> --select source:raw_bare"
                " --write` to add them",
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="model_without_columns",
            call="ctx.columns(ref='order_columns')",
            expected_lines=(
                "probe.sql': model 'order_columns' declares no columns",
                "= help: run `sqb contract generate --from <target> --select order_columns"
                " --write` to add them",
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="unknown_source",
            call="ctx.columns(source='raw_missing')",
            expected_lines=(
                "error[P029]: ctx.columns in '",
                "probe.sql': unknown source 'raw_missing'",
                "= help: pass the name of a source the project declares",
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="unknown_model",
            call="ctx.columns(ref='missing_model')",
            expected_lines=("probe.sql': unknown model 'missing_model'",),
        ),
        MacroColumnsRefusalTestCase(
            description="positional_name",
            call="ctx.columns('raw_orders')",
            expected_lines=("error[P001]", _CALL_HELP),
        ),
        MacroColumnsRefusalTestCase(
            description="both_keywords",
            call="ctx.columns(source='raw_orders', ref='stg_orders')",
            expected_lines=("error[P001]", _CALL_HELP),
        ),
        MacroColumnsRefusalTestCase(
            description="unknown_keyword",
            call="ctx.columns(table='raw_orders')",
            expected_lines=("error[P001]", _CALL_HELP),
        ),
        MacroColumnsRefusalTestCase(
            description="name_not_text",
            call="ctx.columns(source=1)",
            expected_lines=("error[P001]", _CALL_HELP),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_ctx_columns_call_without_columns_to_return_when_compiled_then_it_is_refused(
    test_case: MacroColumnsRefusalTestCase, tmp_path: Path
) -> None:
    """Missing declarations refuse with P029 and how to add them; malformed calls name the form."""
    project_dir: Path = tmp_path / "project"
    prepare_macro_columns_project(project_dir=project_dir)
    write_macro_columns_probe(project_dir=project_dir, call=test_case.call)

    result: subprocess.CompletedProcess[str] = run_reuse_text_compile(
        project_dir=project_dir, args=()
    )

    output: str = result.stdout + result.stderr
    assert result.returncode != 0, output
    for line in test_case.expected_lines:
        assert line in output, output
