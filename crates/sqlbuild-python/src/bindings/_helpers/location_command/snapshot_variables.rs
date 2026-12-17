//! The project's variables for the published target, and the nodes that read them.

use crate::bindings::_helpers::change_selection::fingerprints::{VARS_ATTRIBUTE, referenced_vars};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyString};
use serde_json::Value;
use sqlbuild_core::json::main::dumps::dumps;
use sqlbuild_core::json::models::{JsonDialect, StdlibJsonOptions};
use sqlbuild_orchestration::snapshots::models::{
    PublishedVariables, SnapshotNode, VariableDeclaration,
};
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_base::result_output::main::json_value::json_value;
use sqlbuild_python_front::contracts::main::resolve_target_config::resolve_target_config;
use std::collections::BTreeMap;

/// What the project and local configs set for `target` and what `nodes` read, or `None` when there is neither.
pub(crate) fn variables_document(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    target: &str,
    nodes: &BTreeMap<String, SnapshotNode>,
) -> PyResult<Option<Value>> {
    let mut document = PublishedVariables {
        values: json_values(&field(project_config, "vars")?)?,
        ..PublishedVariables::default()
    };
    for (name, declared) in field(project_config, "var_declarations")?
        .cast_into::<PyDict>()?
        .iter()
    {
        let declared: Bound<'_, PyDict> = declared.cast_into()?;
        let allowed = match declared.get_item("allowed")? {
            Some(values) if !values.is_none() => Some(
                values
                    .try_iter()?
                    .map(|value| json(&value?))
                    .collect::<PyResult<Vec<Value>>>()?,
            ),
            _ => None,
        };
        let description = match declared.get_item("description")? {
            Some(text) if !text.is_none() => Some(text.extract()?),
            _ => None,
        };
        document.declarations.insert(
            name.extract()?,
            VariableDeclaration {
                description,
                allowed,
            },
        );
    }
    let target_config = resolve_target_config(
        project_config.py(),
        project_config,
        local_config,
        &PyString::new(project_config.py(), target).into_any(),
    )?;
    document.target_values = json_values(&field(&target_config, "vars")?)?;
    document
        .target_values
        .extend(json_values(&field(local_config, "vars")?)?);
    for (key, node) in nodes {
        if let Some(sql) = node.raw_sql.as_ref().or(node.compiled_sql.as_ref()) {
            for name in referenced_vars(sql) {
                document
                    .readers
                    .entry(name)
                    .or_default()
                    .insert(key.clone());
            }
        }
        if node
            .python_source
            .as_ref()
            .is_some_and(|source| source.contains(VARS_ATTRIBUTE))
        {
            document.python_readers.insert(key.clone());
        }
    }
    if document == PublishedVariables::default() {
        return Ok(None);
    }
    serde_json::to_value(&document)
        .map(Some)
        .map_err(|error| PyValueError::new_err(error.to_string()))
}

/// Each name's value as JSON; none when `values` is `None`.
fn json_values(values: &Bound<'_, PyAny>) -> PyResult<BTreeMap<String, Value>> {
    if values.is_none() {
        return Ok(BTreeMap::new());
    }
    values
        .cast::<PyDict>()?
        .iter()
        .map(|(name, value)| Ok((name.extract()?, json(&value)?)))
        .collect()
}

/// One value as JSON, or its text when JSON can't hold it, such as a TOML `inf` or `nan`.
fn json(value: &Bound<'_, PyAny>) -> PyResult<Value> {
    let Some(converted) = json_value(value)? else {
        return Ok(Value::String(value.str()?.extract()?));
    };
    let options = StdlibJsonOptions::new(None);
    match dumps(&converted, &JsonDialect::Stdlib(options)).map(|text| serde_json::from_str(&text)) {
        Ok(Ok(parsed)) => Ok(parsed),
        _ => Ok(Value::String(value.str()?.extract()?)),
    }
}
