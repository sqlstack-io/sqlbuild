"""Build failure codes never share a letter with compile diagnostic codes, read from both sources."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from tests.unit.src.sqlbuild.executor.build._test_types import CompileCodeSourceTestCase

_REPOSITORY: Path = Path(__file__).resolve().parents[6]
_BUILD_CODE: re.Pattern[str] = re.compile(r"^BUILD_\w+_CODE: str = \"([A-Z][0-9]{3})\"$", re.M)
_CODE_LITERAL: re.Pattern[str] = re.compile(r"\"([A-Z][0-9]{3})\"")


@pytest.mark.parametrize(
    "test_case",
    [
        CompileCodeSourceTestCase("SQL analysis", "crates/sqlbuild-analysis/src", "*.rs"),
        CompileCodeSourceTestCase("model config", "crates/sqlbuild-model-config/src", "*.rs"),
        CompileCodeSourceTestCase("compiler enums", "crates/sqlbuild-python-base/src", "*.rs"),
        CompileCodeSourceTestCase("compile driver", "crates/sqlbuild-python-compile/src", "*.rs"),
        CompileCodeSourceTestCase("rules", "crates/sqlbuild-rules/src", "*.rs"),
        CompileCodeSourceTestCase("Python compiler", "src/sqlbuild/compiler", "*.py"),
    ],
    ids=lambda case: case.description,
)
def test_given_compile_diagnostic_codes_when_read_beside_build_failure_codes_then_no_letter_is_shared(
    test_case: CompileCodeSourceTestCase,
) -> None:
    build_codes: list[str] = _BUILD_CODE.findall(
        (_REPOSITORY / "src/sqlbuild/executor/build/constants.py").read_text(encoding="utf-8")
    )
    compile_codes: list[str] = _CODE_LITERAL.findall(
        "".join(
            path.read_text(encoding="utf-8")
            for path in (_REPOSITORY / test_case.root).rglob(test_case.pattern)
        )
    )

    assert build_codes and compile_codes, (build_codes, compile_codes)
    assert {code[0] for code in build_codes} & {code[0] for code in compile_codes} == (
        test_case.expected_shared_letters
    ), (sorted(set(build_codes)), sorted(set(compile_codes)))
