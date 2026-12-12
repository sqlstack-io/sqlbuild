from pathlib import Path

import pytest

from scripts.diagnostic_codes.main import check
from scripts.diagnostic_codes.main.check import run_diagnostic_code_check
from tests.unit.scripts.diagnostic_codes.main._test_types import DiagnosticCodeCheckTestCase
from tests.unit.scripts.diagnostic_codes.main.helpers import write_files

LOAD_REFUSAL: dict[str, str] = {
    "src/sqlbuild/executor/load_privileges/constants.py": (
        'LOAD_PRIVILEGE_REFUSED_CODE: str = "N011"\n'
    ),
    "website/src/content/docs/docs/cli/build.mdx": (
        "| Code | Meaning |\n|---|---|\n| `N011` | The load identity can't write. |\n"
    ),
}
EXPIRED_LOGIN: dict[str, str] = {
    "crates/sqlbuild-core/src/test_command/main/test_exit_code.rs": (
        'pub(crate) const LOGIN_EXPIRED_CODE: &str = "N011";\n'
    ),
    "website/src/content/docs/docs/concepts/adapters/snowflake.md": (
        "| Code | Meaning |\n|---|---|\n| `N011` | The login expired mid-build. |\n"
    ),
    "crates/sqlbuild-core/src/build_progress/tests/helpers.rs": (
        'const FIXTURE_CODE: &str = "N011";\n'
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        DiagnosticCodeCheckTestCase(
            description="one change giving N011 a meaning passes on its own",
            files=LOAD_REFUSAL,
            expected_exit_code=0,
            expected_fragments=("Each diagnostic code has one docs row",),
            expected_absent=("N011",),
        ),
        DiagnosticCodeCheckTestCase(
            description="a second change giving N011 another meaning fails in code and docs",
            files={**LOAD_REFUSAL, **EXPIRED_LOGIN},
            expected_exit_code=1,
            expected_fragments=(
                "N011 has 2 rows in the docs code tables "
                "(website/src/content/docs/docs/cli/build.mdx:3, "
                "website/src/content/docs/docs/concepts/adapters/snowflake.md:3)",
                "N011 is defined under 2 names: "
                "LOAD_PRIVILEGE_REFUSED_CODE (src/sqlbuild/executor/load_privileges/constants.py:1), "
                "LOGIN_EXPIRED_CODE (crates/sqlbuild-core/src/test_command/main/test_exit_code.rs:1); "
                "pick a new code",
            ),
            expected_absent=("FIXTURE_CODE",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_changes_to_diagnostic_codes_when_checking_then_fails_only_on_a_second_meaning(
    test_case: DiagnosticCodeCheckTestCase,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setattr(check, "SHARED_CODES", {})
    write_files(tmp_path, test_case.files)

    exit_code: int = run_diagnostic_code_check(["--root", str(tmp_path)])

    output: str = "".join(capsys.readouterr())
    assert exit_code == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert not any(fragment in output for fragment in test_case.expected_absent), output
