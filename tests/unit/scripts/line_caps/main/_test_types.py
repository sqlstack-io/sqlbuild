from dataclasses import dataclass


@dataclass(frozen=True)
class FoldTestCase:
    description: str
    files: dict[str, str]
    expected_status: int
    expected_remaining: tuple[str, ...]
    expected_cap: str
