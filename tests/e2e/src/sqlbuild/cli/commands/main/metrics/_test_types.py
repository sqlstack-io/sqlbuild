from dataclasses import dataclass


@dataclass(frozen=True)
class MetricsSchemaTestCase:
    description: str
    command: tuple[str, ...]
    expected_view_metrics: tuple[str, ...]


@dataclass(frozen=True)
class MetricsRelationTestCase:
    description: str
    replacement: tuple[str, str]
    expected_relation: str
    expected_absent_relation: str


@dataclass(frozen=True)
class MetricsFailureTestCase:
    description: str
    model_file: str
    replacement: tuple[str, str]
    command: tuple[str, ...]
    expected_returncode: int
    expected_stderr_fragment: str


@dataclass(frozen=True)
class MetricsQueryTestCase:
    description: str
    command: tuple[str, ...]
    expected_stdout: str


@dataclass(frozen=True)
class MetricsParquetTestCase:
    description: str
    command: tuple[str, ...]
    expected_rows: list[tuple[object, ...]]


@dataclass(frozen=True)
class MetricsQueryRefusalTestCase:
    description: str
    command: tuple[str, ...]
    expected_returncode: int
    expected_stderr_fragment: str


@dataclass(frozen=True)
class MetricsTargetTestCase:
    description: str
    build: tuple[str, ...]
    connection: tuple[str, str]
    command: tuple[str, ...]
    expected_returncode: int
    expected_stdout: str
    expected_stderr_fragment: str


@dataclass(frozen=True)
class MetricsExportTestCase:
    description: str
    view: str
    expected_relation_type: str
    expected_rows: list[tuple[object, ...]]


@dataclass(frozen=True)
class MetricsExportChangeTestCase:
    description: str
    changed_file: str
    replacement: tuple[str, str]
    expected_rows: list[tuple[object, ...]]


@dataclass(frozen=True)
class MetricsExportRefusalTestCase:
    description: str
    views: str
    expected_stderr_fragments: tuple[str, ...]
    header: tuple[str, str] = ("", "")


@dataclass(frozen=True)
class MetricsExportSelectionTestCase:
    description: str
    selector: str
    expected_rows: tuple[str, ...]
    expected_absent: str


@dataclass(frozen=True)
class MetricsShopTestCase:
    description: str
    query: tuple[str, ...]
    expected_sql: str
