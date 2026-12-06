from collections.abc import Callable
from dataclasses import dataclass

from sqlbuild.executor.run.types import FingerprintRowsWriter


@dataclass(frozen=True)
class RuntimeWatermarkResolverTestCase:
    description: str
    expected_query_count: int


@dataclass(frozen=True)
class FingerprintSetupTestCase:
    description: str
    first_writer_finishes: bool
    expected_requests: tuple[bool, bool]


@dataclass(frozen=True)
class HeldFlushTestCase:
    description: str
    held: tuple[tuple[str, str], ...]
    make_writer: Callable[[list[tuple[str, tuple[str, ...]]]], FingerprintRowsWriter]
    expected_written: tuple[tuple[str, tuple[str, ...]], ...]
    expected_unrecorded: tuple[int, str] | None
