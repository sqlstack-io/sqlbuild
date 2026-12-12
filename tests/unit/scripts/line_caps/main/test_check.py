from pathlib import Path

import pytest

from scripts.line_caps.main.check import run_line_caps_check
from tests.unit.scripts.line_caps._helpers.helpers import CRATE, FENSU
from tests.unit.scripts.line_caps.main._test_types import FoldTestCase

_VALID: str = f'[[allowance]]\ncap = "{CRATE}"\nlines = 26\nreason = "r"\n'
_TYPO: str = '[[allowance]]\ncap = "crates/sqlbuild-pyhton/Cargo.toml"\nlines = 5\nreason = "r"\n'


@pytest.mark.parametrize(
    "test_case",
    [
        FoldTestCase(
            description="valid allowances fold into the cap and their files go",
            files={"a.toml": _VALID},
            expected_status=0,
            expected_remaining=(),
            expected_cap="max_crate_code_lines = 52675",
        ),
        FoldTestCase(
            description="a file with an invalid entry stops the fold and loses nothing",
            files={"a.toml": _VALID + _TYPO},
            expected_status=1,
            expected_remaining=("a.toml",),
            expected_cap="max_crate_code_lines = 52649",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_allowance_files_when_folding_then_only_a_clean_set_folds(
    tmp_path: Path, test_case: FoldTestCase
) -> None:
    (tmp_path / "fensu.toml").write_text(FENSU)
    (tmp_path / "fensu-allowances").mkdir()
    for name, text in test_case.files.items():
        (tmp_path / "fensu-allowances" / name).write_text(text)

    status: int = run_line_caps_check(["--root", str(tmp_path), "--fold"])
    remaining: tuple[str, ...] = tuple(
        sorted(path.name for path in (tmp_path / "fensu-allowances").iterdir())
    )

    assert (status, remaining) == (test_case.expected_status, test_case.expected_remaining)
    assert test_case.expected_cap in (tmp_path / "fensu.toml").read_text()
