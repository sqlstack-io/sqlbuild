from dataclasses import dataclass


@dataclass(frozen=True)
class LineCapBaseTestCase:
    description: str
    event: str
    argument: str
    expected_status: int


@dataclass(frozen=True)
class ComparisonBaseTestCase:
    description: str
    event: str
    argument: str
    checkout: str
    expected_status: int
    expected_base: str
