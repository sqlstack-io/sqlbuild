import pytest

from scripts.line_caps._helpers.growth import growth_errors
from scripts.line_caps.models import Allowance, CapChange
from tests.unit.scripts.line_caps._helpers._test_types import GrowthTestCase

_CRATE: str = "crates/sqlbuild-python/Cargo.toml"


def _allowance(name: str, lines: int) -> Allowance:
    return Allowance(file=f"fensu-allowances/{name}.toml", cap=_CRATE, lines=lines, reason="r")


def _change(
    *,
    base: int,
    head: int,
    added: tuple[Allowance, ...] = (),
    folded: tuple[Allowance, ...] = (),
    head_cap: int = 52649,
) -> CapChange:
    return CapChange(
        base_caps={_CRATE: 52649},
        head_caps={_CRATE: head_cap},
        added=added,
        folded=folded,
        base_counts={_CRATE: base},
        head_counts={_CRATE: head},
    )


@pytest.mark.parametrize(
    "test_case",
    [
        GrowthTestCase(
            description="an allowance equal to the growth",
            change=_change(base=52649, head=52789, added=(_allowance("a", 140),)),
            expected_errors=(),
        ),
        GrowthTestCase(
            description="two pull requests in one merge group, each with its own exact allowance",
            change=_change(
                base=52649, head=52819, added=(_allowance("a", 140), _allowance("b", 30))
            ),
            expected_errors=(),
        ),
        GrowthTestCase(
            description="an allowance with slack above the growth",
            change=_change(base=52649, head=52789, added=(_allowance("a", 150),)),
            expected_errors=(
                f"{_CRATE} grows by 140 code lines, but this change's allowances give 150; "
                "set them to exactly 140",
            ),
        ),
        GrowthTestCase(
            description="growth with no allowance",
            change=_change(base=52649, head=52655),
            expected_errors=(
                f"{_CRATE} grows by 6 code lines, but this change's allowances give 0; "
                "set them to exactly 6",
            ),
        ),
        GrowthTestCase(
            description="an allowance on a change that shrinks the crate",
            change=_change(base=52649, head=52600, added=(_allowance("a", 10),)),
            expected_errors=(
                f"{_CRATE} grows by -49 code lines, but this change adds an allowance of 10; "
                "remove it",
            ),
        ),
        GrowthTestCase(
            description="a cap raised by hand in fensu.toml",
            change=_change(base=52649, head=52649, head_cap=52700),
            expected_errors=(
                f"fensu.toml raises the cap of {_CRATE} by 51, but this change folds only 0 "
                "allowance lines into it; add an allowance file instead",
            ),
        ),
        GrowthTestCase(
            description="a fold of a merged allowance into the cap",
            change=_change(base=52789, head=52789, head_cap=52789, folded=(_allowance("a", 140),)),
            expected_errors=(),
        ),
    ],
    ids=lambda test_case: test_case.description,
)
def test_given_a_change_when_checking_growth_then_allowances_match_it_exactly(
    test_case: GrowthTestCase,
) -> None:
    assert growth_errors(test_case.change) == test_case.expected_errors
