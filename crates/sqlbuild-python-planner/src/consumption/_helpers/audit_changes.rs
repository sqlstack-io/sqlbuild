//! The models whose attached audits differ from the audits their recorded build ran.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use serde_json::Value;
use sqlbuild_analysis::auditing::main::audit_gate_identity::audit_gate_identity;
use sqlbuild_analysis::auditing::models::PlannedAudit;
use sqlbuild_core::fingerprint_identity::constants::AUDIT_GATE_METADATA_KEY;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_project::auditing::main::planned_audit::planned_audit;

const MODEL_ATTACHMENT: &str = "model";

/// Each planned model with a running audit whose binding and definition its recorded audit gate lacks.
pub(crate) fn audits_changed_models(
    plan: &Bound<'_, PyAny>,
    recorded_models: &Bound<'_, PyAny>,
) -> PyResult<BTreeSet<String>> {
    let not_run: Bound<'_, PyAny> = native_field(plan, "audits_not_run")?;
    let mut by_model: BTreeMap<String, Vec<PlannedAudit>> = BTreeMap::new();
    for entry in native_field(plan, "audit_entries")?.try_iter()? {
        let audit: PlannedAudit = planned_audit(&entry?)?;
        if not_run.contains(audit.name.as_str())? {
            continue;
        }
        if let (MODEL_ATTACHMENT, Some(model)) = (
            audit.attachment_kind.as_str(),
            audit.attached_target_name.clone(),
        ) {
            by_model.entry(model).or_default().push(audit);
        }
    }
    let mut changed: BTreeSet<String> = BTreeSet::new();
    for (model, audits) in by_model {
        let recorded: Bound<'_, PyAny> = mapping_get(recorded_models, &model)?;
        if recorded.is_none() {
            continue;
        }
        let ran: HashSet<(String, String)> =
            gate_results(&native_field(&recorded, "metadata_json")?.extract::<String>()?);
        if audit_gate_identity(&audits)
            .audits
            .into_iter()
            .any(|audit| !ran.contains(&(audit.binding_key, audit.definition_fingerprint)))
        {
            changed.insert(model);
        }
    }
    Ok(changed)
}

/// The `(binding_key, definition_fingerprint)` of each audit result the fingerprint's gate records.
fn gate_results(metadata_json: &str) -> HashSet<(String, String)> {
    let metadata: Value = serde_json::from_str(metadata_json).unwrap_or(Value::Null);
    metadata[AUDIT_GATE_METADATA_KEY]["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|result| {
            Some((
                result["binding_key"].as_str()?.to_owned(),
                result["definition_fingerprint"].as_str()?.to_owned(),
            ))
        })
        .collect()
}
