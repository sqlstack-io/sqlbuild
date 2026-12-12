import pytest

from scripts.line_caps._helpers.config import (
    parse_allowances,
    raised_caps,
    tracked_caps,
    with_caps,
)
from tests.unit.scripts.line_caps._helpers._test_types import AllowanceFilesTestCase

_CRATE: str = "crates/sqlbuild-python/Cargo.toml"
_FENSU: str = """[[targets.python.threshold_overrides]]
paths = ["src/sqlbuild/__init__.py"]
thresholds = { max_crate_code_lines = 100000 }
reason = "python"

[[targets.rust.threshold_overrides]]
paths = ["crates/sqlbuild-python/Cargo.toml"]
thresholds = { max_crate_code_lines = 52649 }
reason = "bindings"

[[targets.rust.threshold_overrides]]
paths = ["crates/sqlbuild-python/src/bindings/_helpers"]
thresholds = { max_file_lines = 900 }
reason = "other"
"""


def test_given_fensu_config_when_reading_caps_then_only_rust_crate_caps_count() -> None:
    assert tracked_caps(_FENSU) == {_CRATE: 52649}


def test_given_new_caps_when_rewriting_then_only_that_crate_cap_changes() -> None:
    rewritten: str = with_caps(fensu_text=_FENSU, caps={_CRATE: 52819})
    assert tracked_caps(rewritten) == {_CRATE: 52819}
    assert rewritten == _FENSU.replace("= 52649", "= 52819")


@pytest.mark.parametrize(
    "test_case",
    [
        AllowanceFilesTestCase(
            description="two files that each grow the crate",
            files={
                "fensu-allowances/a.toml": f'[[allowance]]\ncap = "{_CRATE}"\nlines = 140\n'
                'reason = "loader schema"\n',
                "fensu-allowances/b.toml": f'[[allowance]]\ncap = "{_CRATE}"\nlines = 30\n'
                'reason = "query tags"\n',
            },
            expected_lines=(140, 30),
            expected_errors=(),
        ),
        AllowanceFilesTestCase(
            description="an allowance without a reason",
            files={"fensu-allowances/a.toml": f'[[allowance]]\ncap = "{_CRATE}"\nlines = 5\n'},
            expected_lines=(),
            expected_errors=(f"fensu-allowances/a.toml gives no reason for growing {_CRATE}",),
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
                "fensu-allowances/a.toml": f'[[allowance]]\ncap = "{_CRATE}"\nlines = 0\n'
                'reason = "r"\n'
            },
            expected_lines=(),
            expected_errors=(
                f"fensu-allowances/a.toml gives {_CRATE} 0 lines; give a positive whole number",
            ),
        ),
    ],
    ids=lambda test_case: test_case.description,
)
def test_given_allowance_files_when_parsing_then_each_is_read_or_refused(
    test_case: AllowanceFilesTestCase,
) -> None:
    allowances, errors = parse_allowances(files=test_case.files, caps={_CRATE: 52649})
    assert (tuple(a.lines for a in allowances), errors) == (
        test_case.expected_lines,
        test_case.expected_errors,
    )
    assert raised_caps(caps={_CRATE: 52649}, allowances=allowances) == {
        _CRATE: 52649 + sum(test_case.expected_lines)
    }
