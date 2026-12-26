//! A planned audit, read from its `AuditPlanEntry` record.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::auditing::models::{MeasurementFacts, PlannedAudit};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::auditing::constants::MEASUREMENT_MODE;
use crate::auditing::main::audit_thresholds::audit_thresholds;

fn enum_value(value: &Bound<'_, PyAny>) -> PyResult<String> {
    native_field(value, "value")?.extract()
}

/// The audit `audit` plans, with the facts its gate identity hashes.
pub fn planned_audit(audit: &Bound<'_, PyAny>) -> PyResult<PlannedAudit> {
    let measurement: Option<MeasurementFacts> =
        if enum_value(&native_field(audit, "evaluation_mode")?)? == MEASUREMENT_MODE {
            Some(MeasurementFacts {
                value_column: native_field(audit, "value_column")?.extract()?,
                sample_count_column: native_field(audit, "sample_count_column")?.extract()?,
                sample_unit: native_field(audit, "sample_unit")?.extract()?,
                thresholds: audit_thresholds(&native_field(audit, "thresholds")?)?,
                minimum_samples: native_field(audit, "minimum_samples")?.extract()?,
                evidence_unresolved_sql: native_field(audit, "evidence_unresolved_sql")?
                    .extract()?,
                evidence_resolved_sql: native_field(audit, "evidence_resolved_sql")?.extract()?,
            })
        } else {
            None
        };
    Ok(PlannedAudit {
        name: native_field(audit, "name")?.extract()?,
        attachment_kind: enum_value(&native_field(audit, "attachment_kind")?)?,
        attached_target_name: native_field(audit, "attached_target_name")?.extract()?,
        attached_column_name: native_field(audit, "attached_column_name")?.extract()?,
        severity: enum_value(&native_field(audit, "severity")?)?,
        run_scope: enum_value(&native_field(audit, "effective_run_scope")?)?,
        always_run: native_field(audit, "always_run")?.is_truthy()?,
        unresolved_sql: native_field(audit, "unresolved_sql")?.extract()?,
        resolved_sql: native_field(audit, "resolved_sql")?.extract()?,
        measurement,
    })
}
