from dataclasses import dataclass

from scripts.line_caps.models import CapChange


@dataclass(frozen=True)
class GrowthTestCase:
    description: str
    change: CapChange
    expected_errors: tuple[str, ...]


@dataclass(frozen=True)
class AllowanceFilesTestCase:
    description: str
    files: dict[str, str]
    expected_lines: tuple[int, ...]
    expected_errors: tuple[str, ...]


@dataclass(frozen=True)
class CapsTestCase:
    description: str
    fensu_text: str
    expected_caps: dict[str, int]


@dataclass(frozen=True)
class RewriteTestCase:
    description: str
    caps: dict[str, int]
    expected_text: str
