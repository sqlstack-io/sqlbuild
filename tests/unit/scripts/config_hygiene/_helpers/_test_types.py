from dataclasses import dataclass


@dataclass(frozen=True)
class TrackerIdLinesTestCase:
    description: str
    text: str
    expected_lines: tuple[int, ...]
