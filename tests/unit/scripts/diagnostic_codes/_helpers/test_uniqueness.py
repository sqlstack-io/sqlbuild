import pytest

from scripts.diagnostic_codes._helpers.uniqueness import code_errors
from scripts.diagnostic_codes.models import CodeDefinition, SharedCode
from scripts.diagnostic_codes.types import SharedCodeKind
from tests.unit.scripts.diagnostic_codes._helpers._test_types import CodeUniquenessTestCase
from tests.unit.scripts.diagnostic_codes._helpers.helpers import defined, row

_MIRROR: dict[str, SharedCode] = {
    "N009": SharedCode(
        kind=SharedCodeKind.MIRROR,
        names=frozenset({"BUILD_FINGERPRINTS_UNRECORDED_CODE", "FINGERPRINTS_UNRECORDED_CODE"}),
    )
}
_RECORDED_MIRROR: tuple[CodeDefinition, ...] = (
    defined("N009", "BUILD_FINGERPRINTS_UNRECORDED_CODE", "build/constants.py:30"),
    defined("N009", "FINGERPRINTS_UNRECORDED_CODE", "build_progress/constants.rs:31"),
)


@pytest.mark.parametrize(
    "test_case",
    [
        CodeUniquenessTestCase(
            description="one name in Python and Rust and one docs row pass",
            definitions=(
                defined("N012", "BUILD_RESULT_UNRECORDED_CODE", "build/constants.py:9"),
                defined("N012", "BUILD_RESULT_UNRECORDED_CODE", "build/constants.rs:4"),
            ),
            rows=(row("N012", "cli/build.mdx:240"),),
            shared={},
            expected_error_count=0,
            expected_fragments=(),
        ),
        CodeUniquenessTestCase(
            description="two pull requests each documenting the code fail on its second row",
            definitions=(),
            rows=(row("N011", "cli/build.mdx:240"), row("N011", "cli/build.mdx:241")),
            shared={},
            expected_error_count=1,
            expected_fragments=(
                "N011 has 2 rows in the docs code tables (cli/build.mdx:240, cli/build.mdx:241)",
                "give a new meaning a new code",
            ),
        ),
        CodeUniquenessTestCase(
            description="a code under a second constant name fails, naming both",
            definitions=(
                defined("N011", "LOAD_PRIVILEGE_REFUSED_CODE", "load_privileges/constants.py:6"),
                defined("N011", "BUILD_LOGIN_EXPIRED_CODE", "build/constants.py:31"),
            ),
            rows=(),
            shared={},
            expected_error_count=1,
            expected_fragments=(
                "N011 is defined under 2 names: LOAD_PRIVILEGE_REFUSED_CODE "
                "(load_privileges/constants.py:6), BUILD_LOGIN_EXPIRED_CODE",
                "pick a new code if it means something new, or give every copy of the same "
                "meaning one constant name",
            ),
        ),
        CodeUniquenessTestCase(
            description="a recorded shared code with its recorded names passes",
            definitions=_RECORDED_MIRROR,
            rows=(),
            shared=_MIRROR,
            expected_error_count=0,
            expected_fragments=(),
        ),
        CodeUniquenessTestCase(
            description="a recorded shared code under one more name fails, naming the new one",
            definitions=(
                *_RECORDED_MIRROR,
                defined("N009", "RESULT_UNRECORDED_CODE", "results/constants.py:3"),
            ),
            rows=(),
            shared=_MIRROR,
            expected_error_count=1,
            expected_fragments=(
                "N009 is a shared mirror of BUILD_FINGERPRINTS_UNRECORDED_CODE, "
                "FINGERPRINTS_UNRECORDED_CODE and is now also defined as "
                "RESULT_UNRECORDED_CODE (results/constants.py:3)",
                "pick a new code",
            ),
        ),
        CodeUniquenessTestCase(
            description="a recorded shared code now under one name fails until its entry goes",
            definitions=_RECORDED_MIRROR[:1],
            rows=(),
            shared=_MIRROR,
            expected_error_count=1,
            expected_fragments=(
                "N009 is recorded as a shared mirror but is no longer defined under more than "
                "one name: remove its entry from SHARED_CODES",
            ),
        ),
        CodeUniquenessTestCase(
            description="a recorded clash that lost one of three names fails until it is listed",
            definitions=(
                defined("S001", "EMPTY_SELECTOR_CODE", "graph/constants.rs:51"),
                defined("S001", "SEED_LOAD_FAILED_CODE", "seed/constants.py:3"),
            ),
            rows=(),
            shared={
                "S001": SharedCode(
                    kind=SharedCodeKind.CLASH,
                    names=frozenset(
                        {"EMPTY_SELECTOR_CODE", "SEED_LOAD_FAILED_CODE", "UNKNOWN_TARGET"}
                    ),
                )
            },
            expected_error_count=1,
            expected_fragments=(
                "S001 is no longer defined as UNKNOWN_TARGET: remove those names from its "
                "SHARED_CODES entry",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_code_definitions_when_checking_uniqueness_then_reports_each_new_meaning(
    test_case: CodeUniquenessTestCase,
) -> None:
    errors: tuple[str, ...] = code_errors(
        definitions=test_case.definitions, rows=test_case.rows, shared=test_case.shared
    )

    found: str = "\n".join(errors)
    assert len(errors) == test_case.expected_error_count, errors
    assert all(fragment in found for fragment in test_case.expected_fragments), errors
