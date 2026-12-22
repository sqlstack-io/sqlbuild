"""Test types for seed e2e tests."""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass(frozen=True)
class SeedE2ETestCase:
    """Test case for sqb seed e2e verification."""

    description: str
    expected_exit_code: int
    expected_seed_name: str
    expected_data: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    expected_stdout_fragments: tuple[str, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class SeedTargetTemplateE2ETestCase:
    """A target schema template a seed and a model both resolve, and where each lands."""

    description: str
    target_schema: str
    expected_schemas: dict[str, str]


@dataclass(frozen=True)
class SeedJsonOutputTestCase:
    """Expected canonical standalone seed JSON output."""

    description: str
    expected_exit_code: int
    expected_status: str
    expected_summary: dict[str, int]
    expected_assets: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class SeedYamlAuditE2ETestCase:
    """Test case for the documented seed YAML audit example."""

    description: str
    audit_sql: str
    seed_csv: str
    expected_exit_code: int
    expected_output_fragments: tuple[str, ...]


@dataclass(frozen=True)
class SeedAuditPromotionE2ETestCase:
    """A second build of a seed whose rows changed, and what its audits leave in the table."""

    description: str
    expression_severity: str
    second_csv: str
    expected_exit_code: int
    expected_rows: tuple[tuple[object, ...], ...]
    expected_output_fragments: tuple[str, ...]
    expected_next_plan: str
    settings_config: str = ""


@dataclass(frozen=True)
class SeedColumnNamesE2ETestCase:
    """A seed whose headers need quoting, and the rows a model reads back from it."""

    description: str
    expected_rows: tuple[tuple[object, ...], ...]
