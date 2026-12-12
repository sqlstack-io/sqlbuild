from dataclasses import dataclass


@dataclass(frozen=True)
class FocusTestCase:
    description: str
    changed: tuple[str, ...]
    expected_shards: tuple[str, ...]
