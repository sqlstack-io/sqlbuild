from dataclasses import dataclass, field

from sqlbuild._native import MeasurementThresholds
from sqlbuild.compiler.auditing.types import (
    AuditAttachmentKind,
    AuditOutcome,
    AuditRunScope,
    AuditSeverity,
)


@dataclass(frozen=True)
class RenderAuditSqlTestCase:
    description: str
    unresolved_sql: str
    model_locations: dict[str, str]
    source_map_entries: dict[str, tuple[str | None, str | None, str | None]]
    expected_sql_fragment: str
    relation_overrides: dict[str, str] | None = None
    seed_locations: dict[str, str] = field(default_factory=dict)
    adapter_name: str | None = None


@dataclass(frozen=True)
class AuditGateIdentityTestCase:
    description: str
    prod_resolved_sql: str
    dev_resolved_sql: str
    unresolved_sql: str
    expected_definition_equal: bool
    expected_execution_equal: bool
    expected_binding_set_equal: bool
    dev_attached_column_name: str | None = None
    severity: AuditSeverity = AuditSeverity.ERROR


@dataclass(frozen=True)
class AuditGateAggregateIdentityTestCase:
    description: str
    expected_binding_set_equal: bool
    expected_blocking_set_equal: bool


@dataclass(frozen=True)
class AuditGateSingleFieldIdentityTestCase:
    description: str
    left_unresolved_sql: str
    left_resolved_sql: str
    right_unresolved_sql: str
    right_resolved_sql: str
    expected_definition_equal: bool
    expected_execution_equal: bool
    left_run_scope: AuditRunScope = AuditRunScope.FINAL
    right_run_scope: AuditRunScope = AuditRunScope.FINAL
    left_attachment_kind: AuditAttachmentKind = AuditAttachmentKind.MODEL
    right_attachment_kind: AuditAttachmentKind = AuditAttachmentKind.MODEL
    left_always_run: bool = False
    right_always_run: bool = False


@dataclass(frozen=True)
class ParseAuditInstanceTestCase:
    description: str
    raw_audit: object
    expected_definition_name: str
    expected_always_run: bool
    expected_argument_keys: tuple[str, ...]


@dataclass(frozen=True)
class ParseAuditInstanceErrorTestCase:
    description: str
    raw_audit: object
    expected_error_fragment: str


@dataclass(frozen=True)
class MeasurementPolicyParsingTestCase:
    description: str
    expected_minimum_samples: int


@dataclass(frozen=True)
class AuditIdentityPinTestCase:
    description: str
    expected_binding_key: str
    expected_definition_fingerprint: str
    expected_execution_fingerprint: str


@dataclass(frozen=True)
class MeasurementIdentityTestCase:
    description: str
    expected_identity_changed: bool


@dataclass(frozen=True)
class EvaluateMeasurementTestCase:
    description: str
    measured_value: float
    thresholds: MeasurementThresholds
    expected_outcome: AuditOutcome
    sample_count: int | None = None
    minimum_samples: int | None = None


@dataclass(frozen=True)
class InvalidMeasuredValueTestCase:
    description: str
    measured_value: float
    expected_error_message: str


@dataclass(frozen=True)
class ParseAuditInstancesTestCase:
    description: str
    raw_audits: object | None
    null_as_empty: bool
    expected_definition_names: tuple[str, ...]


@dataclass(frozen=True)
class ParseAuditInstancesErrorTestCase:
    description: str
    raw_audits: object | None
    null_as_empty: bool
    expected_message: str


@dataclass(frozen=True)
class KeywordCallErrorTestCase:
    description: str
    arguments: tuple[object, ...]
    keywords: dict[str, object]
    expected_message: str
