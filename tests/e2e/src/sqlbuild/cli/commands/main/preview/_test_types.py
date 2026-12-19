from dataclasses import dataclass

from tests.e2e.src.sqlbuild.cli.commands.main.preview.helpers import PreviewOutcome


@dataclass(frozen=True)
class PreviewReadTestCase:
    description: str
    command: tuple[str, ...]
    expected_returncode: int
    expected_outcome: PreviewOutcome


@dataclass(frozen=True)
class PreviewTextErrorTestCase:
    description: str
    command: tuple[str, ...]
    expected_stderr_fragments: tuple[str, ...]
    expected_returncode: int = 1


@dataclass(frozen=True)
class PreviewLimitTestCase:
    description: str
    limit: int
    expected_rows: int
