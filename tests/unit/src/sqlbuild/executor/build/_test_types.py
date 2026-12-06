from dataclasses import dataclass


@dataclass(frozen=True)
class CompileCodeSourceTestCase:
    description: str
    root: str
    pattern: str
    expected_shared_letters: frozenset[str] = frozenset()
