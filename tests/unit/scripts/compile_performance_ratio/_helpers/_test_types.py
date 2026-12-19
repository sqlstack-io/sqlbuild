"""Test-case models for the same-runner compile performance ratio guard."""

from dataclasses import dataclass, field

from scripts.compile_performance_ratio.models import CompileComparison, CompileRun


@dataclass(frozen=True)
class RatioFailuresTestCase:
    description: str
    comparisons: tuple[CompileComparison, ...]
    modes: tuple[str, ...]
    max_ratio: float
    expected_failures: tuple[str, ...]
    mode_max_ratios: dict[str, float] = field(default_factory=dict)


@dataclass(frozen=True)
class ComparisonMarkdownTestCase:
    description: str
    comparisons: tuple[CompileComparison, ...]
    failures: tuple[str, ...]
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class OneModelEditTestCase:
    description: str
    model_files: dict[str, str]
    revisions: int
    expected_paths: tuple[str, ...]
    expected_files: dict[str, str]


@dataclass(frozen=True)
class OneModelEditErrorTestCase:
    description: str
    model_files: dict[str, str]
    expected_message: str


@dataclass(frozen=True)
class MedianPhasesTestCase:
    description: str
    runs: tuple[CompileRun, ...]
    expected_phases: dict[str, float]


@dataclass(frozen=True)
class CacheUseTestCase:
    description: str
    run: CompileRun
    mode: str
    models: int = 3000
    expected_result: None = None


@dataclass(frozen=True)
class CacheUseErrorTestCase:
    description: str
    run: CompileRun
    mode: str
    expected_message: str
    models: int = 3000


@dataclass(frozen=True)
class UncachedMatchTestCase:
    description: str
    incremental_report: str
    uncached_report: str
    incremental_files: dict[str, str]
    uncached_files: dict[str, str]
    expected_message: str = ""
    expected_result: None = None


@dataclass(frozen=True)
class WarmAlternationTestCase:
    description: str
    runs: int
    expected_compiles: int
