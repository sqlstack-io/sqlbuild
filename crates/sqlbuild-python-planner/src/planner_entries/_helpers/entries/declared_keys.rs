//! The key constraints a plan entry writes, and the note for foreign keys that stay audit-only.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyString, PyTuple};
use sqlbuild_host::entries::models::AdapterHost;
use sqlbuild_model_config::header_metadata::models::{DeclaredKeys, ForeignKey};
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::construct::enum_member::enum_member;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_project::compiled_views::main::compiled_models::declared_keys::declared_keys;
use sqlbuild_python_project::compiled_views::main::compiled_models::name_object::name_object;
use sqlbuild_python_project::planner_strategy::models::CursorInputLookups;

use crate::planner_strategy::main::strategy::materialization_of::materialization_of;
use crate::planner_strategy::main::values::text::text;
use sqlbuild_sqltext::resolution::main::reference_spans::reference_spans;

/// The code of the note naming a model's foreign keys that only their audits check.
const AUDIT_ONLY_FOREIGN_KEYS_CODE: &str = "AUDIT_ONLY_FOREIGN_KEYS";
/// The materializations whose tables carry the keys they declare.
const KEYED_MATERIALIZATIONS: [&str; 2] = ["table", "incremental"];

/// The keys a plan entry writes to the warehouse.
#[derive(Debug, Default)]
pub(crate) struct PlannedKeys {
    /// The primary key's columns, in key order; empty when none is written.
    pub(crate) primary: Vec<String>,
    /// Each written foreign key as `(columns, target relation, target columns)`.
    pub(crate) foreign: Vec<(Vec<String>, String, Vec<String>)>,
    /// The note for the model's foreign keys that only their audits check.
    pub(crate) note: Option<String>,
}

/// The keys `model` writes on `dialect`'s warehouse; none where the warehouse takes no keys.
pub(crate) fn planned_keys<'py>(
    model: &Bound<'py, PyAny>,
    lookups: &CursorInputLookups<'py>,
    dialect: &Bound<'py, Dialect>,
) -> PyResult<PlannedKeys> {
    if dialect.get().local()
        || !dialect
            .syntax_value("supports_declared_keys")?
            .is_truthy()?
    {
        return Ok(PlannedKeys::default());
    }
    let keys: DeclaredKeys = declared_keys(model)?;
    let mut foreign: Vec<(Vec<String>, String, Vec<String>)> = Vec::new();
    let mut audit_only: Vec<&ForeignKey> = Vec::new();
    for key in &keys.foreign {
        match target_relation(model, key, lookups, dialect)? {
            Some(relation) => foreign.push((key.columns.clone(), relation, key.fields.clone())),
            None => audit_only.push(key),
        }
    }
    Ok(PlannedKeys {
        primary: keys.primary,
        foreign,
        note: (!audit_only.is_empty()).then(|| audit_only_message(&audit_only)),
    })
}

/// The entry fields `(declared_primary_key, declared_foreign_keys)` of `keys`.
pub(crate) fn key_fields<'py>(
    py: Python<'py>,
    keys: &PlannedKeys,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let foreign: Vec<Bound<'py, PyTuple>> = keys
        .foreign
        .iter()
        .map(|(columns, relation, fields)| {
            PyTuple::new(
                py,
                [
                    PyTuple::new(py, columns)?.into_any(),
                    PyString::new(py, relation).into_any(),
                    PyTuple::new(py, fields)?.into_any(),
                ],
            )
        })
        .collect::<PyResult<_>>()?;
    Ok((
        PyTuple::new(py, &keys.primary)?.into_any(),
        PyTuple::new(py, foreign)?.into_any(),
    ))
}

/// The plan note `message` for `model_name`'s audit-only foreign keys.
pub(crate) fn audit_only_note<'py>(
    model_name: &Bound<'py, PyAny>,
    message: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = model_name.py();
    new_record_with(
        py,
        RecordId::PlanWarning,
        &[
            ("model_name", model_name.clone()),
            (
                "severity",
                enum_member(py, RecordId::WarningSeverity, "INFO")?,
            ),
            (
                "code",
                PyString::new(py, AUDIT_ONLY_FOREIGN_KEYS_CODE).into_any(),
            ),
            ("message", PyString::new(py, message).into_any()),
        ],
    )
}

/// The relation `key` references, when it is another table or incremental model whose primary key is `key`'s fields, in order.
fn target_relation<'py>(
    model: &Bound<'py, PyAny>,
    key: &ForeignKey,
    lookups: &CursorInputLookups<'py>,
    dialect: &Bound<'py, Dialect>,
) -> PyResult<Option<String>> {
    let py: Python<'py> = model.py();
    let Some(target) = reference_spans(&key.to, "ref").into_iter().next() else {
        return Ok(None);
    };
    let referenced: Bound<'py, PyAny> = lookups.models_by_name.get(py, &target.name)?;
    if referenced.is_none() || text(&name_object(model)?)? == target.name {
        return Ok(None);
    }
    if !KEYED_MATERIALIZATIONS.contains(&text(&materialization_of(&referenced)?)?.as_str()) {
        return Ok(None);
    }
    let primary: Vec<String> = declared_keys(&referenced)?.primary;
    let matches: bool = primary.len() == key.fields.len()
        && primary
            .iter()
            .zip(&key.fields)
            .all(|(column, field)| column.eq_ignore_ascii_case(field));
    if !matches {
        return Ok(None);
    }
    let location: Bound<'py, PyAny> = mapping_get(&lookups.model_locations, &target.name)?;
    if location.is_none() {
        return Ok(None);
    }
    call_with(
        &host_entry(py, AdapterHost::ResolveRelationLocationQualifiedName)?,
        &[
            ("adapter", dialect.clone().into_any()),
            ("location", location),
        ],
    )?
    .extract()
    .map(Some)
}

/// Which of the model's foreign keys only their audits check, and why.
fn audit_only_message(keys: &[&ForeignKey]) -> String {
    let listed: Vec<String> = keys
        .iter()
        .map(|key| {
            format!(
                "({}) to {} ({})",
                key.columns.join(", "),
                key.to,
                key.fields.join(", ")
            )
        })
        .collect();
    format!(
        "foreign key{} {} {} checked by {} audit only: the warehouse gets a FOREIGN KEY only when \
         it references another table or incremental model whose declared primary key is exactly \
         those fields, in that order",
        if keys.len() == 1 { "" } else { "s" },
        listed.join(", "),
        if keys.len() == 1 { "is" } else { "are" },
        if keys.len() == 1 { "its" } else { "their" },
    )
}
