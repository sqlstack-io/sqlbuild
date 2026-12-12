from dataclasses import dataclass


@dataclass(frozen=True)
class DiagnosticCodeCheckTestCase:
    description: str
    files: dict[str, str]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_absent: tuple[str, ...]
