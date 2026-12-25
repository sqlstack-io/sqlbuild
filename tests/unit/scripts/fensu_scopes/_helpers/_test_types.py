from dataclasses import dataclass


@dataclass(frozen=True)
class FensuScopeTestCase:
    description: str
    config: str
    constants: str
    expected_errors: tuple[str, ...]
