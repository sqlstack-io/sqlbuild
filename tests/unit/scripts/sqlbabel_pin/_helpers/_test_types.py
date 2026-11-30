from collections.abc import Mapping
from dataclasses import dataclass


@dataclass(frozen=True)
class SqlBabelPinTestCase:
    description: str
    dependencies: tuple[str, ...]
    workspace_dependencies: Mapping[str, object]
    tags: Mapping[str, str]
    lock_sources: Mapping[str, str]
    expected_errors: tuple[str, ...]
