import pytest
from rules.order_inputs import order_inputs, order_regions

from sqlbuild.rules.testing import RuleCase, evaluate_rule

CASES = (
    RuleCase(
        description="plain order", source="MODEL (); SELECT 1 AS id", expected_finding_count=0
    ),
)


@pytest.mark.parametrize("test_case", CASES, ids=lambda case: case.description)
def test_order_inputs(test_case):
    result = evaluate_rule(rule=order_inputs, test_case=test_case)
    assert result.finding_count == test_case.expected_finding_count


@pytest.mark.parametrize("test_case", CASES, ids=lambda case: case.description)
def test_order_regions(test_case):
    result = evaluate_rule(rule=order_regions, test_case=test_case)
    assert result.finding_count == test_case.expected_finding_count
