from __future__ import annotations

import pytest

from scripts.delta_compile_series._helpers.outcomes import judged
from scripts.delta_compile_series.models import DeltaCompileEdit, DeltaCompileOutcome
from tests.unit.scripts.delta_compile_series._helpers._test_types import JudgedTestCase

_VERIFIED_DELTA: str = "Full compile: the delta compile is being verified\ndelta compile verified\n"


@pytest.mark.parametrize(
    "test_case",
    [
        JudgedTestCase(
            description="a verified delta where one was expected is a delta",
            stderr=_VERIFIED_DELTA,
            expected_fallback_reason=None,
            reverted=False,
            after_failure=False,
            expected_judgement=(True, None),
        ),
        JudgedTestCase(
            description="a verified delta where a fallback was expected is reported",
            stderr=_VERIFIED_DELTA,
            expected_fallback_reason="sqlbuild_project.toml changed",
            reverted=True,
            after_failure=True,
            expected_judgement=(
                False,
                "expected a fallback for 'sqlbuild_project.toml changed', got None",
            ),
        ),
        JudgedTestCase(
            description="a full compile naming the expected reason is a fallback",
            stderr="Full compile: sqlbuild_project.toml changed\n",
            expected_fallback_reason="sqlbuild_project.toml changed",
            reverted=False,
            after_failure=False,
            expected_judgement=(False, None),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_compile_output_when_judging_then_verification_is_not_a_fallback(
    test_case: JudgedTestCase,
) -> None:
    judgement: tuple[bool, str | None] = judged(
        outcome=DeltaCompileOutcome(0, "", test_case.stderr),
        edit=DeltaCompileEdit(
            kind="config",
            pattern="",
            replacement="",
            fallback_reason=test_case.expected_fallback_reason,
        ),
        reverted=test_case.reverted,
        others_edited=False,
        after_failure=test_case.after_failure,
    )

    assert judgement == test_case.expected_judgement, test_case.description
