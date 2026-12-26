//! Audit gate identities of planned audits, built as `AuditGateIdentity` objects.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyTuple};
use pyo3::{IntoPyObject, pyfunction};
use sqlbuild_analysis::auditing::main::audit_gate_identity::audit_gate_identity;
use sqlbuild_analysis::auditing::models::{GateIdentity, PlannedAudit};
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_project::auditing::main::planned_audit::planned_audit;

fn keyword_call<'py>(
    callable: &Bound<'py, PyAny>,
    pairs: Vec<(&str, Bound<'py, PyAny>)>,
) -> PyResult<Bound<'py, PyAny>> {
    let keywords: Bound<'py, PyDict> = PyDict::new(callable.py());
    for (name, value) in pairs {
        keywords.set_item(name, value)?;
    }
    callable.call((), Some(&keywords))
}

/// Target-neutral and target-specific identity hashes for planned audits.
#[pyfunction]
#[pyo3(signature = (*, audits))]
pub(crate) fn build_audit_gate_identity<'py>(
    py: Python<'py>,
    audits: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let entries: Vec<Bound<'py, PyAny>> = audits.try_iter()?.collect::<PyResult<_>>()?;
    let planned: Vec<PlannedAudit> = entries.iter().map(planned_audit).collect::<PyResult<_>>()?;
    let gate: GateIdentity = audit_gate_identity(&planned);
    let identity_type: Bound<'py, PyAny> = record_class(py, RecordId::AuditIdentity)?;
    let mut identities: Vec<Bound<'py, PyAny>> = Vec::with_capacity(gate.audits.len());
    for identity in gate.audits {
        let entry: &Bound<'py, PyAny> = &entries[identity.index];
        identities.push(keyword_call(
            &identity_type,
            vec![
                (
                    "binding_key",
                    identity.binding_key.into_pyobject(py)?.into_any(),
                ),
                ("audit_name", native_field(entry, "name")?),
                (
                    "definition_fingerprint",
                    identity
                        .definition_fingerprint
                        .into_pyobject(py)?
                        .into_any(),
                ),
                (
                    "execution_fingerprint",
                    identity.execution_fingerprint.into_pyobject(py)?.into_any(),
                ),
                ("severity", native_field(entry, "severity")?),
                (
                    "run_scope_phase",
                    native_field(entry, "effective_run_scope")?.getattr("value")?,
                ),
                (
                    "attachment_kind",
                    native_field(entry, "attachment_kind")?.getattr("value")?,
                ),
                (
                    "attached_target_name",
                    native_field(entry, "attached_target_name")?,
                ),
                (
                    "attached_column_name",
                    native_field(entry, "attached_column_name")?,
                ),
                ("always_run", native_field(entry, "always_run")?),
            ],
        )?);
    }
    keyword_call(
        &record_class(py, RecordId::AuditGateIdentity)?,
        vec![
            (
                "binding_set_hash",
                gate.binding_set_hash.into_pyobject(py)?.into_any(),
            ),
            (
                "blocking_set_hash",
                gate.blocking_set_hash.into_pyobject(py)?.into_any(),
            ),
            ("audits", PyTuple::new(py, identities)?.into_any()),
        ],
    )
}
