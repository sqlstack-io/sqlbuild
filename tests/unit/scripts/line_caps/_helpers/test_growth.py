import pytest

from scripts.line_caps._helpers.growth import growth_errors
from tests.unit.scripts.line_caps._helpers._test_types import GrowthTestCase
from tests.unit.scripts.line_caps._helpers.helpers import CRATE, allowance, cap_change


@pytest.mark.parametrize(
    "test_case",
    [
        GrowthTestCase(
            description="an allowance equal to the growth",
            change=cap_change(base=52649, head=52789, added=(allowance(name="a", lines=140),)),
            expected_errors=(),
        ),
        GrowthTestCase(
            description="two pull requests in one merge group, each with its own exact allowance",
            change=cap_change(
                base=52649,
                head=52819,
                added=(allowance(name="a", lines=140), allowance(name="b", lines=30)),
            ),
            expected_errors=(),
        ),
        GrowthTestCase(
            description="an allowance with slack above the growth",
            change=cap_change(base=52649, head=52789, added=(allowance(name="a", lines=150),)),
            expected_errors=(
                f"{CRATE} grows by 140 code lines, but this change's allowances give 150; "
                "set them to exactly 140",
            ),
        ),
        GrowthTestCase(
            description="growth with no allowance",
            change=cap_change(base=52649, head=52655),
            expected_errors=(
                f"{CRATE} grows by 6 code lines, but this change's allowances give 0; "
                "set them to exactly 6",
            ),
        ),
        GrowthTestCase(
            description="an allowance on a change that shrinks the crate",
            change=cap_change(base=52649, head=52600, added=(allowance(name="a", lines=10),)),
            expected_errors=(
                f"{CRATE} grows by -49 code lines, but this change adds an allowance of 10; "
                "remove it",
            ),
        ),
        GrowthTestCase(
            description="a cap raised by hand in fensu.toml",
            change=cap_change(base=52649, head=52649, head_cap=52700),
            expected_errors=(
                f"fensu.toml raises the cap of {CRATE} by 51, but this change folds only 0 "
                "allowance lines into it; add an allowance file instead",
            ),
        ),
        GrowthTestCase(
            description="a merge group where another pull request shrinks the crate",
            change=cap_change(
                base=52649, head=52655, added=(allowance(name="a", lines=10),), exact=False
            ),
            expected_errors=(),
        ),
        GrowthTestCase(
            description="a merge group that shrinks the crate overall",
            change=cap_change(
                base=52649, head=52634, added=(allowance(name="a", lines=10),), exact=False
            ),
            expected_errors=(),
        ),
        GrowthTestCase(
            description="a merge group that grows past its allowances",
            change=cap_change(
                base=52649, head=52665, added=(allowance(name="a", lines=10),), exact=False
            ),
            expected_errors=(
                f"{CRATE} grows by 16 code lines in this merge group, but its allowances give "
                "only 10",
            ),
        ),
        GrowthTestCase(
            description="a fold of a merged allowance into the cap",
            change=cap_change(
                base=52789, head=52789, head_cap=52789, folded=(allowance(name="a", lines=140),)
            ),
            expected_errors=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_change_when_checking_growth_then_allowances_match_it_exactly(
    test_case: GrowthTestCase,
) -> None:
    assert growth_errors(test_case.change) == test_case.expected_errors
