"""Repository audit for mandatory raw statement boundaries."""

from __future__ import annotations

import ast
from pathlib import Path

from scripts.raw_statement_audit._helpers.scan import collect_functions, function_violations
from scripts.raw_statement_audit.constants import (
    AUDITED_ROOTS,
)


def audit_raw_statement_calls(*, source_root: Path) -> tuple[str, ...]:
    """Return raw statement calls found outside the approved low-level modules."""

    violations: list[str] = []
    for relative_root in AUDITED_ROOTS:
        for path in sorted((source_root / relative_root).rglob("*.py")):
            relative_path: str = path.relative_to(source_root).as_posix()
            tree: ast.Module = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
            for qualified_name, function in collect_functions(tree):
                violations.extend(
                    function_violations(
                        relative_path=relative_path,
                        qualified_name=qualified_name,
                        function=function,
                    )
                )
    return tuple(violations)
