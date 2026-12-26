from dataclasses import dataclass


@dataclass(frozen=True)
class SessionQueryTestCase:
    """Tables a local test reads, and the rows its query returns in the local runner's session."""

    description: str
    setup: tuple[str, ...]
    query: str
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RefusedExecutionTestCase:
    """A conversion SQLBabel refuses while a local test runs, and the text its error must hold."""

    description: str
    refusal: dict[str, str]
    expected_text: str
