from dataclasses import dataclass


@dataclass(frozen=True)
class DagnetCopiesTestCase:
    description: str
    sqlbuild_files: tuple[tuple[str, str], ...]
    allowed: str
    expected_errors: tuple[str, ...]
