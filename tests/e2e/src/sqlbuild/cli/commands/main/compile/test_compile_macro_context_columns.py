"""Macros read declared source and model columns with ctx.columns, and recompile when they change."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from sqlbuild._native import DELTA_COMPILE_DISABLE_ENV_VAR
from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    MacroColumnsEditTestCase,
    MacroColumnsInferenceTestCase,
    MacroColumnsInferredEditTestCase,
    MacroColumnsReaderTestCase,
    MacroColumnsReadTestCase,
    MacroColumnsRefusalTestCase,
    MacroColumnsTemplatedContractTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    MacroCallStoreRun,
    compiled_text,
    edited_macro_columns_compile,
    macro_call_store_compile,
    prepare_macro_columns_project,
    replace_project_text,
    run_reuse_text_compile,
    stored_macro_columns_compile,
    write_macro_columns_probe,
    write_project_file,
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
_CYCLE_FILES: tuple[tuple[str, str], ...] = (
    (
        "sql/macros/python/first_column.py",
        'def first_column(ctx, name: str) -> str:\n    """The first column of a model."""\n'
        "    return ctx.columns(ref=name)[0][0]\n",
    ),
    (
        "sql/models/cycle_a.sql",
        "MODEL (description \"Named after B\");\n\nSELECT 1 AS @py.first_column('cycle_b')\n",
    ),
    (
        "sql/models/cycle_b.sql",
        "MODEL (description \"Named after A\");\n\nSELECT 1 AS @py.first_column('cycle_a')\n",
    ),
)
_INFERRED_READER_FILES: tuple[tuple[str, str], ...] = (
    (
        "sql/models/orders_copy.sql",
        'MODEL (description "Every staged order column");\n\nSELECT *\nFROM __ref("stg_orders")\n',
    ),
    (
        "sql/models/inferred_cast.sql",
        'MODEL (description "The copied orders, cast to their inferred types");\n\n'
        "SELECT @py.model_column_list('orders_copy')\nFROM __ref(\"orders_copy\")\n",
    ),
)
_INFERRED_CAST_SQL: str = "SELECT CAST(currency_code AS VARCHAR) AS currency_code, CAST(amount AS DECIMAL(18,2)) AS amount"
_ORDERS_COPY: tuple[str, str] = _INFERRED_READER_FILES[0]
_PARTLY_TYPED: tuple[str, str] = (
    "sql/models/partly_typed.sql",
    "MODEL (\n"
    '  description "Orders that describe their columns",\n'
    "  contract enforced,\n"
    '  columns (amount (description "The amount"), order_id (type INT)),\n'
    ");\n\n"
    'SELECT order_id, amount\nFROM __ref("stg_orders")\n',
)
_TYPES_MACRO: tuple[str, str] = (
    "sql/macros/python/types.py",
    'def column_types(ctx, name: str) -> str:\n    """Each column\'s type, as text."""\n'
    "    return \"'\" + ','.join(str(kind) for _, kind in ctx.columns(ref=name)) + \"'\"\n",
)
_TYPES_FUNCTION: tuple[str, str] = (
    "sql/functions/sql/with_types.sql",
    "FUNCTION (\n"
    '  description "x and the column types",\n'
    "  arguments (x VARCHAR),\n"
    "  returns VARCHAR,\n"
    ");\n\n"
    "x || @py.column_types('partly_typed')\n",
)
_OPEN_ORDERS: tuple[str, str] = (
    "sql/models/open_orders.sql",
    "MODEL (\n"
    '  description "Orders that declare one column",\n'
    '  columns (order_id (type INT, description "The order")),\n'
    ");\n\n"
    'SELECT order_id, amount, currency_code\nFROM __ref("stg_orders")\n',
)
_COUNT_MACRO: tuple[str, str] = (
    "sql/macros/python/count.py",
    'def column_count(ctx, name: str) -> str:\n    """How many columns."""\n'
    "    return str(len(ctx.columns(ref=name)))\n",
)
_GUARDED_READ: str = (
    'MODEL (description "The copied orders, guarded");\n\n'
    "SELECT @py.guarded_columns('orders_copy')\nFROM __ref(\"orders_copy\")\n"
)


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
            description="read_model_drops_contract_enforced_in_a_delta_compile",
            earlier_edits=(),
            relative_path="sql/models/stg_orders.sql",
            replacements=(("  contract enforced,\n", ""),),
            env=(),
            expected_model="staged_columns.sql",
            expected_sql=(
                "SELECT CAST(order_id AS INTEGER) AS order_id, CAST(amount AS DECIMAL(18,2)) AS"
                " amount, CAST(currency_code AS VARCHAR) AS currency_code,"
                " CAST(amount_usd AS DECIMAL(18,2)) AS amount_usd\n"
            ),
            expected_stderr_line=(
                "Full compile: model stg_orders changed the columns it declares, which a macro reads"
            ),
            expected_logged_calls=3,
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
            description="model_whose_columns_cannot_be_inferred",
            call="ctx.columns(ref='opaque')",
            expected_lines=(
                "probe.sql': model 'opaque' declares no columns, and its columns cannot be"
                " inferred: it selects columns compile cannot list, such as `*` from a relation"
                " whose columns are not known",
                "= help: declare every column of the model under `contract enforced` in its"
                " MODEL header",
            ),
            files=(
                (
                    "sql/models/opaque.sql",
                    'MODEL (description "Every column of a bare source");\n\n'
                    'SELECT *\nFROM __source("raw_bare")\n',
                ),
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="open_model_whose_columns_cannot_be_inferred",
            call="ctx.columns(ref='opaque')",
            expected_lines=(
                "probe.sql': model 'opaque' declares columns without `contract enforced`, so"
                " ctx.columns returns its inferred columns, and they cannot be inferred: it"
                " selects columns compile cannot list, such as `*` from a relation whose columns"
                " are not known",
                "= help: declare every column of the model under `contract enforced` in its"
                " MODEL header",
            ),
            files=(
                (
                    "sql/models/opaque.sql",
                    "MODEL (\n"
                    '  description "Every column of a bare source",\n'
                    "  columns (id (type INTEGER)),\n"
                    ");\n\n"
                    'SELECT *\nFROM __source("raw_bare")\n',
                ),
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="function_body_reads_an_open_model",
            call="ctx.columns(source='raw_regions')",
            expected_lines=(
                "plus_count.sql': model 'open_orders' declares columns without `contract"
                " enforced`, so ctx.columns returns its inferred columns, and they are not"
                " available here",
                "= help: declare every column of the model under `contract enforced` in its"
                " MODEL header",
            ),
            files=(
                _OPEN_ORDERS,
                _COUNT_MACRO,
                (
                    "sql/functions/sql/plus_count.sql",
                    "FUNCTION (\n"
                    '  description "x plus the column count",\n'
                    "  arguments (x INTEGER),\n"
                    "  returns INTEGER,\n"
                    ");\n\n"
                    "x + @py.column_count('open_orders')\n",
                ),
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="audit_body_reads_an_open_model",
            call="ctx.columns(source='raw_regions')",
            expected_lines=(
                "open_count.sql': model 'open_orders' declares columns without `contract"
                " enforced`, so ctx.columns returns its inferred columns, and they are not"
                " available here",
            ),
            files=(
                _OPEN_ORDERS,
                _COUNT_MACRO,
                (
                    "sql/audits/singular/open_count.sql",
                    'AUDIT ();\n\nSELECT order_id\nFROM __ref("open_orders")\n'
                    "WHERE @py.column_count('open_orders') < 0\n",
                ),
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="unit_test_body_reads_an_open_model",
            call="ctx.columns(source='raw_regions')",
            expected_lines=(
                "test_open_orders__count.sql': model 'open_orders' declares columns without"
                " `contract enforced`, so ctx.columns returns its inferred columns, and they are"
                " not available here",
            ),
            files=(
                _OPEN_ORDERS,
                _COUNT_MACRO,
                (
                    "tests/unit/test_open_orders__count.sql",
                    'TEST (name "open_orders__count");\n\n'
                    "WITH __ref__stg_orders AS (\n"
                    "  SELECT 1 AS order_id, 10 AS amount, 'usd' AS currency_code\n"
                    "),\n\n"
                    "__expected__open_orders AS (\n"
                    "  SELECT 1 AS order_id, 10 AS amount, 'usd' AS currency_code\n"
                    ")\n\n"
                    "SELECT @py.column_count('open_orders')\n",
                ),
            ),
        ),
        MacroColumnsRefusalTestCase(
            description="models_reading_each_others_inferred_columns",
            call="ctx.columns(ref='cycle_a')",
            expected_lines=(
                "model 'cycle_b' declares no columns, and its columns cannot be inferred: its"
                " macros read inferred columns in a cycle: cycle_b -> cycle_a -> cycle_b",
            ),
            files=_CYCLE_FILES,
        ),
        MacroColumnsRefusalTestCase(
            description="model_columns_with_sql_validation_off",
            call="ctx.columns(ref='order_columns')",
            expected_lines=(
                "probe.sql': model 'order_columns' declares no columns, and its columns cannot"
                " be inferred: its SQL is not analysed",
            ),
            args=("--no-sql-analysis",),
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
    for relative_path, content in test_case.files:
        write_project_file(project_dir, relative_path, content)
    write_macro_columns_probe(project_dir=project_dir, call=test_case.call)

    result: subprocess.CompletedProcess[str] = run_reuse_text_compile(
        project_dir=project_dir, args=test_case.args
    )

    output: str = result.stdout + result.stderr
    assert result.returncode != 0, output
    for line in test_case.expected_lines:
        assert line in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        MacroColumnsInferenceTestCase(
            description="model_without_declarations",
            files=(),
            call="ctx.columns(ref='order_columns')",
            expected_probe=(
                "SELECT (('order_id', 'INTEGER'), ('amount', 'DECIMAL(18, 2)'),"
                " ('currency_code', 'VARCHAR'), ('amount_usd', 'DECIMAL(18, 2)')) AS probe"
            ),
        ),
        MacroColumnsInferenceTestCase(
            description="model_over_a_model_whose_macro_reads_inferred_columns",
            files=(
                (
                    "sql/models/inferred_cast.sql",
                    'MODEL (description "The raw order columns, cast");\n\n'
                    "SELECT @py.model_column_list('order_columns')\n"
                    'FROM __ref("order_columns")\n',
                ),
                (
                    "sql/models/cast_copy.sql",
                    'MODEL (description "A copy of the cast columns");\n\n'
                    'SELECT *\nFROM __ref("inferred_cast")\n',
                ),
            ),
            call="ctx.columns(ref='cast_copy')",
            expected_probe=(
                "SELECT (('order_id', 'INTEGER'), ('amount', 'DECIMAL(18,2)'),"
                " ('currency_code', 'VARCHAR'), ('amount_usd', 'DECIMAL(18,2)')) AS probe"
            ),
        ),
        MacroColumnsInferenceTestCase(
            description="declared_columns_with_and_without_types",
            files=(
                (
                    "sqlbuild_project.toml",
                    'name = "columns_demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                    '[connection]\ndatabase = "columns.duckdb"\n\n'
                    '[targets.dev]\nschema = "analytics"\n\n'
                    "[scopes]\nenforce_placement = false\n\n"
                    "[settings]\ncheck_declared_columns = false\n",
                ),
                (
                    "sql/models/partly_typed.sql",
                    "MODEL (\n"
                    '  description "Orders that describe their columns",\n'
                    "  columns (\n"
                    '    amount (description "The amount"),\n'
                    '    refunded (description "Not selected"),\n'
                    "    order_id (type INT),\n"
                    "  ),\n"
                    ");\n\n"
                    'SELECT order_id, amount\nFROM __ref("order_columns")\n',
                ),
            ),
            call="tuple((name, kind or '-') for name, kind in ctx.columns(ref='partly_typed'))",
            expected_probe="SELECT (('order_id', 'INT'), ('amount', 'DECIMAL(18, 2)')) AS probe",
        ),
        MacroColumnsInferenceTestCase(
            description="enforced_declared_columns_with_and_without_types",
            files=(
                (
                    "sqlbuild_project.toml",
                    'name = "columns_demo"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                    '[connection]\ndatabase = "columns.duckdb"\n\n'
                    '[targets.dev]\nschema = "analytics"\n\n'
                    "[scopes]\nenforce_placement = false\n\n"
                    "[settings]\ncheck_declared_columns = false\n",
                ),
                (
                    "sql/models/partly_typed.sql",
                    "MODEL (\n"
                    '  description "Orders that describe their columns",\n'
                    "  contract enforced,\n"
                    "  columns (\n"
                    '    amount (description "The amount"),\n'
                    "    order_id (type INT),\n"
                    "  ),\n"
                    ");\n\n"
                    'SELECT order_id, amount\nFROM __ref("order_columns")\n',
                ),
            ),
            call="tuple((name, kind or '-') for name, kind in ctx.columns(ref='partly_typed'))",
            expected_probe="SELECT (('amount', 'DECIMAL(18, 2)'), ('order_id', 'INT')) AS probe",
        ),
        MacroColumnsInferenceTestCase(
            description="open_model_returns_every_output_column_with_declared_types",
            files=(_OPEN_ORDERS,),
            call="ctx.columns(ref='open_orders')",
            expected_probe=(
                "SELECT (('order_id', 'INT'), ('amount', 'DECIMAL(18,2)'),"
                " ('currency_code', 'VARCHAR')) AS probe"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_models_without_full_declarations_when_macros_read_them_then_inferred_columns_answer(
    test_case: MacroColumnsInferenceTestCase, tmp_path: Path
) -> None:
    """Inferred columns answer for undeclared models and fill untyped declared columns by name."""
    project_dir: Path = tmp_path / "project"
    prepare_macro_columns_project(project_dir=project_dir)
    for relative_path, content in test_case.files:
        write_project_file(project_dir, relative_path, content)
    write_macro_columns_probe(project_dir=project_dir, call=test_case.call)

    result: subprocess.CompletedProcess[str] = run_reuse_text_compile(
        project_dir=project_dir, args=()
    )

    assert result.returncode == 0, result.stdout + result.stderr
    probe: Path = project_dir / "target" / "compiled" / "sql" / "models" / "probe.sql"
    assert probe.read_text(encoding="utf-8").strip() == test_case.expected_probe


@pytest.mark.parametrize(
    "test_case",
    [
        MacroColumnsTemplatedContractTestCase(
            description="templated_contract_expanding_to_enforced_keeps_declared_order",
            contract="enforced",
            expected_probe="SELECT ('amount', 'order_id') AS probe",
        ),
        MacroColumnsTemplatedContractTestCase(
            description="templated_contract_expanding_to_none_keeps_select_order",
            contract="none",
            expected_probe="SELECT ('order_id', 'amount') AS probe",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_templated_contract_when_a_macro_reads_the_model_then_the_expanded_contract_decides(
    test_case: MacroColumnsTemplatedContractTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A `${ENV:...}` contract is read as it expands, so positional column lists keep their order."""
    monkeypatch.setenv("ORDERED_CONTRACT", test_case.contract)
    project_dir: Path = tmp_path / "project"
    prepare_macro_columns_project(project_dir=project_dir)
    write_project_file(
        project_dir,
        "sql/models/ordered.sql",
        "MODEL (\n"
        '  description "Orders declared out of select order",\n'
        '  contract "${ENV:ORDERED_CONTRACT}",\n'
        "  columns (amount (type DECIMAL(18, 2)), order_id (type INTEGER)),\n"
        ");\n\n"
        'SELECT order_id, amount\nFROM __ref("stg_orders")\n',
    )
    write_macro_columns_probe(
        project_dir=project_dir, call="tuple(name for name, _ in ctx.columns(ref='ordered'))"
    )

    result: subprocess.CompletedProcess[str] = run_reuse_text_compile(
        project_dir=project_dir, args=()
    )

    assert result.returncode == 0, result.stdout + result.stderr
    probe: Path = project_dir / "target" / "compiled" / "sql" / "models" / "probe.sql"
    assert probe.read_text(encoding="utf-8").strip() == test_case.expected_probe


@pytest.mark.parametrize(
    "test_case",
    [
        MacroColumnsInferredEditTestCase(
            description="read_model_edit",
            edits=(("sql/models/orders_copy.sql", "SELECT *\n", "SELECT *, 1 AS extra\n"),),
            expected_stderr_line=(
                "Full compile: model orders_copy decides the inferred columns a macro reads"
            ),
            expected_sql="CAST(extra AS INTEGER) AS extra",
        ),
        MacroColumnsInferredEditTestCase(
            description="open_read_model_gains_a_column",
            files=(
                (
                    "sql/models/orders_copy.sql",
                    "MODEL (\n"
                    '  description "Every staged order column",\n'
                    "  columns (order_id (type INT)),\n"
                    ");\n\n"
                    'SELECT *\nFROM __ref("stg_orders")\n',
                ),
            ),
            edits=(("sql/models/orders_copy.sql", "SELECT *\n", "SELECT *, 1 AS extra\n"),),
            expected_stderr_line=(
                "Full compile: model orders_copy decides the inferred columns a macro reads"
            ),
            expected_sql="CAST(extra AS INTEGER) AS extra",
        ),
        MacroColumnsInferredEditTestCase(
            description="edit_upstream_of_the_read_model",
            edits=(
                ("sql/models/stg_orders.sql", "SELECT order_id", "SELECT -- staged\n  order_id"),
            ),
            expected_stderr_line=(
                "Full compile: model stg_orders decides the inferred columns a macro reads"
            ),
            expected_sql=_INFERRED_CAST_SQL,
        ),
        MacroColumnsInferredEditTestCase(
            description="reader_edit",
            edits=(
                ("sql/models/inferred_cast.sql", "SELECT @py", "-- Cast every column.\nSELECT @py"),
            ),
            expected_stderr_line="Compiled 1 changed file(s) against the previous compile",
            expected_sql="-- Cast every column.\n" + _INFERRED_CAST_SQL,
        ),
        MacroColumnsInferredEditTestCase(
            description="reader_newly_reads_an_edited_undeclared_model",
            edits=(
                (
                    "sql/models/order_columns.sql",
                    "SELECT @py",
                    "-- Every raw column.\nSELECT @py",
                ),
                ("sql/models/inferred_cast.sql", "('orders_copy')", "('order_columns')"),
            ),
            expected_stderr_line=(
                "Full compile: model order_columns decides the inferred columns a macro reads"
            ),
            expected_sql=(
                "SELECT CAST(order_id AS INTEGER) AS order_id, CAST(amount AS DECIMAL(18, 2)) AS amount"
            ),
        ),
        MacroColumnsInferredEditTestCase(
            description="edit_of_a_model_only_a_function_body_reads",
            files=(_PARTLY_TYPED, _TYPES_MACRO, _TYPES_FUNCTION),
            edits=(
                ("sql/models/partly_typed.sql", "SELECT order_id", "SELECT -- typed\n  order_id"),
            ),
            expected_stderr_line="Compiled 1 changed file(s) against the previous compile",
            expected_sql=_INFERRED_CAST_SQL,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_stored_compile_when_models_deciding_inferred_reads_change_then_readers_recompile(
    test_case: MacroColumnsInferredEditTestCase, tmp_path: Path
) -> None:
    """Edits to a read model or its upstream models compile fully; a reader edit stays a delta."""
    project_dir: Path = tmp_path / "project"
    prepare_macro_columns_project(project_dir=project_dir)
    for relative_path, content in _INFERRED_READER_FILES + test_case.files:
        write_project_file(project_dir, relative_path, content)
    (tmp_path / "extlib").mkdir()
    stored: MacroCallStoreRun = macro_call_store_compile(
        project_dir=project_dir,
        extlib=tmp_path / "extlib",
        log_path=tmp_path / "calls.log",
        project_reuse=True,
        extra_env=(),
    )
    assert stored.incremental.returncode == 0, stored.incremental.stderr

    for relative_path, old, new in test_case.edits:
        replace_project_text(project_dir, relative_path, old, new)
    run: MacroCallStoreRun = macro_call_store_compile(
        project_dir=project_dir,
        extlib=tmp_path / "extlib",
        log_path=tmp_path / "calls.log",
        project_reuse=True,
        extra_env=(),
    )

    assert run.incremental.returncode == 0, run.incremental.report + run.incremental.stderr
    assert run.matches
    assert test_case.expected_sql in compiled_text(run=run.incremental, suffix="inferred_cast.sql")
    assert test_case.expected_stderr_line in run.incremental.stderr, run.incremental.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        MacroColumnsReaderTestCase(
            description="function_body_reads_declared_untyped_columns",
            files=(
                (
                    "sql/models/partly_typed.sql",
                    "MODEL (\n"
                    '  description "Orders that describe their columns",\n'
                    "  contract enforced,\n"
                    '  columns (amount (description "The amount"), order_id (type INT)),\n'
                    ");\n\n"
                    'SELECT order_id, amount\nFROM __ref("stg_orders")\n',
                ),
                (
                    "sql/macros/python/count.py",
                    'def column_count(ctx, name: str) -> str:\n    """How many columns."""\n'
                    "    return str(len(ctx.columns(ref=name)))\n",
                ),
                (
                    "sql/functions/sql/plus_count.sql",
                    "FUNCTION (\n"
                    '  description "x plus the column count",\n'
                    "  arguments (x INTEGER),\n"
                    "  returns INTEGER,\n"
                    ");\n\n"
                    "x + @py.column_count('partly_typed')\n",
                ),
            ),
            expected_compiled=(("sql/functions/sql/plus_count.sql", "x + 2\n"),),
        ),
        MacroColumnsReaderTestCase(
            description="models_sharing_a_guarded_call_get_the_inferred_columns",
            files=(
                _ORDERS_COPY,
                (
                    "sql/macros/python/guard.py",
                    'def guarded_columns(ctx, name: str) -> str:\n    """Names, or a fallback."""\n'
                    "    try:\n"
                    "        return ', '.join(column for column, _ in ctx.columns(ref=name))\n"
                    "    except Exception:\n"
                    "        return '0 AS fallback'\n",
                ),
                ("sql/models/guarded_a.sql", _GUARDED_READ),
                ("sql/models/guarded_b.sql", _GUARDED_READ),
            ),
            expected_compiled=tuple(
                (
                    f"sql/models/guarded_{name}.sql",
                    "SELECT currency_code, amount, amount_usd, order_id\n",
                )
                for name in ("a", "b")
            ),
        ),
        MacroColumnsReaderTestCase(
            description="model_shares_a_call_with_a_function_body_while_it_waits",
            files=(
                _PARTLY_TYPED,
                _TYPES_MACRO,
                _TYPES_FUNCTION,
                (
                    "sql/models/typed_reader.sql",
                    'MODEL (description "The partly typed columns\' types");\n\n'
                    "SELECT @py.column_types('partly_typed') AS types\n",
                ),
            ),
            expected_compiled=(
                ("sql/models/typed_reader.sql", "SELECT 'DECIMAL(18,2),INT' AS types"),
            ),
        ),
        MacroColumnsReaderTestCase(
            description="held_model_calls_a_table_function_with_too_many_arguments",
            files=(
                _ORDERS_COPY,
                (
                    "sql/functions/sql/orders_for.sql",
                    "FUNCTION (\n"
                    '  description "Orders of one id",\n'
                    "  arguments (p_id INTEGER),\n"
                    "  returns table (order_id INTEGER),\n"
                    ");\n\n"
                    'SELECT order_id FROM __ref("stg_orders") WHERE order_id = p_id\n',
                ),
                (
                    "sql/models/held_tf.sql",
                    'MODEL (description "Waits for inferred columns, then calls a function");\n\n'
                    "SELECT @py.model_column_list('orders_copy')\nFROM __ref(\"orders_copy\")\n"
                    'WHERE EXISTS (SELECT 1 FROM __table_fn("orders_for")(1, 2))\n',
                ),
            ),
            expected_exit_code=1,
            expected_output=(
                "error[P001]: Model file sql/models/held_tf.sql table function 'orders_for'"
                " expects 1 argument but received 2"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_column_readers_outside_one_model_render_when_compiled_then_they_see_the_columns(
    test_case: MacroColumnsReaderTestCase, tmp_path: Path
) -> None:
    """Function bodies read declarations, held renders are not replayed, and held calls are checked."""
    project_dir: Path = tmp_path / "project"
    prepare_macro_columns_project(project_dir=project_dir)
    for relative_path, content in test_case.files:
        write_project_file(project_dir, relative_path, content)

    result: subprocess.CompletedProcess[str] = run_reuse_text_compile(
        project_dir=project_dir, args=()
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_output in output, output
    for relative_path, expected in test_case.expected_compiled:
        compiled: Path = project_dir / "target" / "compiled" / relative_path
        assert expected in compiled.read_text(encoding="utf-8"), compiled.read_text(
            encoding="utf-8"
        )
