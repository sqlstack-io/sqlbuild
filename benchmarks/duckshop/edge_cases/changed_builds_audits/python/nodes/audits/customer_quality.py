"""Checks every staged customer table runs."""

from python.nodes.shared.limits import HIGHEST_CUSTOMER_ID
from sqlbuild.audits import AuditCase, AuditSeverity, audit_factory


@audit_factory
def customer_quality() -> list[AuditCase]:
    """Customer ids stay in the range the loader issues."""
    return [
        AuditCase(
            name="customer_id_in_range",
            definition="expression_is_true",
            arguments={"expression": f"customer_id <= {HIGHEST_CUSTOMER_ID}"},
            severity=AuditSeverity.ERROR,
        )
    ]
