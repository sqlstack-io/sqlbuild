"""How a local run reports a seed whose typed load SQLBabel will not convert."""

from pathlib import Path

import pytest

from sqlbuild.executor.local._helpers import seeds
from sqlbuild.executor.local._helpers.seeds import local_seed_cast
from sqlbuild.executor.local.constants import (
    CONVERTED_DIALECT,
    SEED_TYPE_REASON_CATEGORY,
    SQLBABEL_PANIC_CATEGORY,
)
from sqlbuild.executor.local.models import ConvertedSql, LocalRefusal, LocalSeed, LocalSeedCast
from tests.unit.src.sqlbuild.executor.local._helpers._test_types import SeedCastRefusalTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        SeedCastRefusalTestCase(
            description="a refused type is the project's to change",
            refusal={"code": "SB301", "category": "type", "construct": "GEOGRAPHY", "reason": "no"},
            expected_category=SEED_TYPE_REASON_CATEGORY,
            expected_help=True,
        ),
        SeedCastRefusalTestCase(
            description="a panic is a SQLBabel bug",
            refusal={
                "category": SQLBABEL_PANIC_CATEGORY,
                "construct": "byte index 13 is not a char boundary",
                "reason": "report it",
            },
            expected_category=SQLBABEL_PANIC_CATEGORY,
            expected_help=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sqlbabel_refuses_a_seed_cast_when_planned_locally_then_the_refusal_says_who_acts(
    test_case: SeedCastRefusalTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    csv_file: Path = tmp_path / "regions.csv"
    _ = csv_file.write_text("region_id,area\n1,POINT(0 0)\n", encoding="utf-8")
    refused: ConvertedSql = ConvertedSql(
        converted=False, sql="", macros=(), refusals=(test_case.refusal,), rendered=""
    )
    monkeypatch.setattr(seeds, "converted", lambda **_: refused)

    result: LocalSeedCast | tuple[LocalRefusal, ...] = local_seed_cast(
        seed=LocalSeed(
            name="regions",
            file_path=csv_file,
            path="sql/seeds/regions.csv",
            columns=(("region_id", "NUMBER(38, 0)"), ("area", "GEOGRAPHY")),
            csv_settings=None,
        ),
        text_table="regions_text",
        dialect=CONVERTED_DIALECT,
        time_zone=None,
        help="declare a type DuckDB can load",
    )

    assert not isinstance(result, LocalSeedCast)
    assert {refusal.category for refusal in result} == {test_case.expected_category}
    assert all((refusal.help is not None) == test_case.expected_help for refusal in result)
