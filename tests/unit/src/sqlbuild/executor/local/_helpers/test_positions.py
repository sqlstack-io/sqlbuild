"""Where a refusal is placed, and the help SQLBuild gives for it."""

from types import SimpleNamespace

import pytest

from sqlbuild.executor.local import models
from sqlbuild.executor.local._helpers.positions import (
    macro_place,
    placed_refusal,
    sqlbuild_help,
)
from sqlbuild.executor.local.constants import GENERATED_SQL_NOTE
from sqlbuild.executor.local.models import LocalRefusal, MacroPlace, Segment
from tests.unit.src.sqlbuild.executor.local._helpers._test_types import (
    MacroPlaceTestCase,
    PlacedRefusalTestCase,
    SqlbuildHelpTestCase,
)

_HASHING_MACRO: str = (
    "def status_hash(column):\n"
    '    """Hash a status column."""\n'
    "    # HASH(...) differs between engines\n"
    '    return f"HASH({column})"\n'
)

_ORDERS_SQL: str = "SELECT order_id,\n  IFF(paid, 1, 0) AS paid_flag\nFROM raw_orders"
_COMPARISON_SQL: str = (
    "WITH __actual__ AS (\n"
    f"{_ORDERS_SQL}\n"
    "), __diff__ AS (SELECT * FROM __actual__ EXCEPT ALL SELECT * FROM __expected__)\n"
    "SELECT COUNT(*) FROM __diff__"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlbuildHelpTestCase(
            description="a known difference is allowed in SQLBuild's own settings",
            help_text=(
                "allow it with hash = true under [testing.local] allow in sqlbuild_project.toml;"
                " `sqlquack explain hash` says when it is safe"
            ),
            expected_help=(
                "allow it for local tests in sqlbuild_project.toml with"
                " `[testing.local] allow = { hash = true }`;"
                " `sqlquack explain hash` says when it is safe"
            ),
        ),
        SqlbuildHelpTestCase(
            description="SQLQuack's source files are SQLBuild's",
            help_text="declare it in a source file of the project (`sources/*.yml`)",
            expected_help="declare it in a source file of the project (`sql/sources/`)",
        ),
        SqlbuildHelpTestCase(
            description="other help is unchanged",
            help_text="run this test on the warehouse",
            expected_help="run this test on the warehouse",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sqlquack_help_when_shown_then_points_at_sqlbuild_settings(
    test_case: SqlbuildHelpTestCase,
) -> None:
    assert sqlbuild_help(test_case.help_text) == test_case.expected_help


@pytest.mark.parametrize(
    "test_case",
    [
        MacroPlaceTestCase(
            description="a function is found where the macro calls it, not in its docstring",
            call="@py.status_hash",
            token="HASH(status)",
            raw_source=_HASHING_MACRO,
            expected_place=MacroPlace(
                path="python/macros/hashing.py",
                line=4,
                column=14,
                snippet='    return f"HASH({column})"',
            ),
        ),
        MacroPlaceTestCase(
            description="a construct the macro's source does not write has no place",
            call="@py.status_hash",
            token="IS_DOUBLE(payload)",
            raw_source=_HASHING_MACRO,
            expected_place=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_refusal_in_macro_output_when_placing_then_finds_the_macro_source_line(
    test_case: MacroPlaceTestCase,
) -> None:
    macro: SimpleNamespace = SimpleNamespace(
        raw_source=test_case.raw_source, relative_path="python/macros/hashing.py"
    )

    assert (
        macro_place(call=test_case.call, token=test_case.token, macros={"status_hash": macro})
        == test_case.expected_place
    )


@pytest.mark.parametrize(
    "test_case",
    [
        PlacedRefusalTestCase(
            description="a span over the whole statement is placed where the model writes it",
            refused=_COMPARISON_SQL,
            construct="function: IFF",
            expected_path="sql/models/orders.sql",
            expected_line=3,
            expected_generated=False,
        ),
        PlacedRefusalTestCase(
            description="a span over the whole statement is placed where the test writes it",
            refused=_COMPARISON_SQL,
            construct="function: TRY_PARSE_JSON",
            expected_path="tests/unit/test_orders.sql",
            expected_line=2,
            expected_generated=False,
        ),
        PlacedRefusalTestCase(
            description="a whole-statement span without a construct stays on the test, unlined",
            refused=_COMPARISON_SQL,
            construct="",
            expected_path="tests/unit/test_orders.sql",
            expected_line=None,
            expected_generated=False,
        ),
        PlacedRefusalTestCase(
            description="a whole-statement construct no project file writes is SQLBuild's",
            refused=_COMPARISON_SQL,
            construct="keyword: EXCEPT",
            expected_path="tests/unit/test_orders.sql",
            expected_line=None,
            expected_generated=True,
        ),
        PlacedRefusalTestCase(
            description="a construct only SQLBuild's comparison writes is placed on the test",
            refused="EXCEPT ALL",
            construct="keyword: EXCEPT",
            expected_path="tests/unit/test_orders.sql",
            expected_line=None,
            expected_generated=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_refusal_outside_one_model_when_placing_then_never_names_the_compiled_file(
    test_case: PlacedRefusalTestCase,
) -> None:
    model_start: int = _COMPARISON_SQL.index(_ORDERS_SQL)
    sources: models.TestSources = models.TestSources(
        sql=_COMPARISON_SQL,
        segments=(
            Segment(start=model_start, end=model_start + len(_ORDERS_SQL), origin="model 'orders'"),
        ),
        test_path="tests/unit/test_orders.sql",
        test_text="-- the orders test\nWITH raw AS (SELECT TRY_PARSE_JSON('{}') AS doc)\n",
        mocked_models=frozenset(),
        models={
            "orders": SimpleNamespace(
                relative_path="sql/models/orders.sql", authored_sql=f"-- orders\n{_ORDERS_SQL}"
            )
        },
        chain_sql={"orders": _ORDERS_SQL},
        dialect="duckdb",
    )
    start: int = _COMPARISON_SQL.index(test_case.refused)

    refusal: LocalRefusal = placed_refusal(
        refusal={
            "category": "unsupported",
            "construct": test_case.construct,
            "span": {"start": start, "end": start + len(test_case.refused)},
            "help": "rewrite it",
        },
        sources=sources,
    )

    assert (refusal.path, refusal.line, refusal.generated) == (
        test_case.expected_path,
        test_case.expected_line,
        test_case.expected_generated,
    )
    assert (GENERATED_SQL_NOTE in refusal.notes) is test_case.expected_generated
    assert refusal.help == "rewrite it"
