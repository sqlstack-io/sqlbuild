from collections.abc import Callable

import pytest

from scripts.diagnostic_codes._helpers.definitions import (
    docs_rows,
    python_definitions,
    rust_definitions,
)
from scripts.diagnostic_codes.models import CodeDefinition
from tests.unit.scripts.diagnostic_codes._helpers._test_types import CodeDefinitionsTestCase

_READERS: dict[str, Callable[..., tuple[CodeDefinition, ...]]] = {
    "python": python_definitions,
    "rust": rust_definitions,
    "docs": docs_rows,
}

_PYTHON: str = '''"""Codes."""
SEED_LOAD_FAILED_CODE: str = "S001"
PLAIN_CODE = "S002"
LABEL: str = "S001 seed"
LOWER = "s001"


class LocalRunRefusedError(Exception):
    code: str = "T007"
'''

_RUST: str = """//! Codes.
pub(crate) const TIMEOUT_CODE: &str = "C417";
const UNKNOWN_CODE: &'static str = "P001";
const PREFIX: &str = "C4";
const LIMIT: usize = 417;
"""

_DOCS: str = """| Code | Meaning |
|---|---|
| `N011` | A load its identity can't write. |
| N012 | Unquoted, not a code row. |
A load fails with `N011`.
```text
| `N013` | inside an example |
```
"""


@pytest.mark.parametrize(
    "test_case",
    [
        CodeDefinitionsTestCase(
            description="Python module constants and exception class codes, not other strings",
            language="python",
            text=_PYTHON,
            expected_definitions=(
                ("S001", "SEED_LOAD_FAILED_CODE", 2),
                ("S002", "PLAIN_CODE", 3),
                ("T007", "LocalRunRefusedError.code", 9),
            ),
        ),
        CodeDefinitionsTestCase(
            description="Rust string constants with any visibility, not other values",
            language="rust",
            text=_RUST,
            expected_definitions=(("C417", "TIMEOUT_CODE", 2), ("P001", "UNKNOWN_CODE", 3)),
        ),
        CodeDefinitionsTestCase(
            description="docs rows that open with a code, not mentions or fenced examples",
            language="docs",
            text=_DOCS,
            expected_definitions=(("N011", "", 3),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_source_text_when_reading_codes_then_finds_each_definition_with_its_line(
    test_case: CodeDefinitionsTestCase,
) -> None:
    found: tuple[CodeDefinition, ...] = _READERS[test_case.language](
        location="file", text=test_case.text
    )

    assert (
        tuple((item.code, item.name, int(item.location.rsplit(":", 1)[1])) for item in found)
        == test_case.expected_definitions
    )
