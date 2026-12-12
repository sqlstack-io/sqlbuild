from dataclasses import dataclass

from scripts.diagnostic_codes.models import CodeDefinition, SharedCode


@dataclass(frozen=True)
class CodeUniquenessTestCase:
    description: str
    definitions: tuple[CodeDefinition, ...]
    rows: tuple[CodeDefinition, ...]
    shared: dict[str, SharedCode]
    expected_error_count: int
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class CodeDefinitionsTestCase:
    description: str
    language: str
    text: str
    expected_definitions: tuple[tuple[str, str, int], ...]
