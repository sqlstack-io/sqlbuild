import pytest

from scripts.line_caps._helpers.config import (
    parse_allowances,
    raised_caps,
    tracked_caps,
    with_caps,
)
from tests.unit.scripts.line_caps._helpers._test_types import (
    AllowanceFilesTestCase,
    CapsTestCase,
    RewriteTestCase,
)
from tests.unit.scripts.line_caps._helpers.helpers import CRATE, FENSU


@pytest.mark.parametrize(
    "test_case",
    [
        CapsTestCase(
            description="only Rust crate code-line caps count",
            fensu_text=FENSU,
            expected_caps={CRATE: 52649},
        ),
        CapsTestCase(
            description="a config with no Rust crate cap",
            fensu_text=FENSU.replace("max_crate_code_lines = 52649", "max_file_lines = 52649"),
            expected_caps={},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_fensu_config_when_reading_caps_then_only_rust_crate_caps_count(
    test_case: CapsTestCase,
) -> None:
    caps: dict[str, int] = tracked_caps(test_case.fensu_text)

    assert caps == test_case.expected_caps


@pytest.mark.parametrize(
    "test_case",
    [
        RewriteTestCase(
            description="a raised crate cap changes only that crate's line",
            caps={CRATE: 52819},
            expected_text=FENSU.replace("= 52649", "= 52819"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_new_caps_when_rewriting_then_only_that_crate_cap_changes(
    test_case: RewriteTestCase,
) -> None:
    rewritten: str = with_caps(fensu_text=FENSU, caps=test_case.caps)

    assert rewritten == test_case.expected_text


@pytest.mark.parametrize(
    "test_case",
    [
        AllowanceFilesTestCase(
            description="two files that each grow the crate",
            files={
                "fensu-allowances/a.toml": f'[[allowance]]\ncap = "{CRATE}"\nlines = 140\n'
                'reason = "loader schema"\n',
                "fensu-allowances/b.toml": f'[[allowance]]\ncap = "{CRATE}"\nlines = 30\n'
                'reason = "query tags"\n',
            },
            expected_lines=(140, 30),
            expected_errors=(),
        ),
        AllowanceFilesTestCase(
            description="an allowance without a reason",
            files={"fensu-allowances/a.toml": f'[[allowance]]\ncap = "{CRATE}"\nlines = 5\n'},
            expected_lines=(),
            expected_errors=(f"fensu-allowances/a.toml gives no reason for growing {CRATE}",),
        ),
        AllowanceFilesTestCase(
            description="an allowance for a crate with no cap",
            files={
                "fensu-allowances/a.toml": '[[allowance]]\ncap = "crates/x/Cargo.toml"\n'
                'lines = 5\nreason = "r"\n'
            },
            expected_lines=(),
            expected_errors=(
                "fensu-allowances/a.toml names 'crates/x/Cargo.toml', which no Rust "
                "max_crate_code_lines override caps",
            ),
        ),
        AllowanceFilesTestCase(
            description="a zero allowance",
            files={
                "fensu-allowances/a.toml": f'[[allowance]]\ncap = "{CRATE}"\nlines = 0\n'
                'reason = "r"\n'
            },
            expected_lines=(),
            expected_errors=(
                f"fensu-allowances/a.toml gives {CRATE} 0 lines; give a positive whole number",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_allowance_files_when_parsing_then_each_is_read_or_refused(
    test_case: AllowanceFilesTestCase,
) -> None:
    allowances, errors = parse_allowances(files=test_case.files, caps={CRATE: 52649})
    assert (tuple(a.lines for a in allowances), errors) == (
        test_case.expected_lines,
        test_case.expected_errors,
    )
    assert raised_caps(caps={CRATE: 52649}, allowances=allowances) == {
        CRATE: 52649 + sum(test_case.expected_lines)
    }
