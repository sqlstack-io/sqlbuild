//! The SQLLoad project a load runs as, its connection's templates expanded as the target's are.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_load::loads::main::run_project_text::run_project_text;
use sqlbuild_load::loads::models::LoadTarget;
use sqlbuild_load::source_connections::main::source_connections::source_connections;
use sqlbuild_load::source_connections::models::TemplatedSetting;
use sqlbuild_python_base::boundary::main::json_value_to_python::json_value_to_python;
use sqlbuild_python_base::boundary::main::optional_text::optional_text;

use crate::compile_driver::_helpers::load_defaults::with_load_defaults;
use crate::compile_driver::_helpers::source_connections::{
    CONNECTION_TEMPLATES, target_connection_roles, template_texts, toml_value,
};
use crate::compile_driver::models::{ConnectionRoles, ProjectConfiguration};
use crate::model_config::main::config::expanded_template_data::expanded_template_data;

/// The session SQLLoad's target writes through: the target's own warehouse connection.
pub(crate) const WAREHOUSE_SESSION: &str = "sqlbuild_warehouse";
/// What a load's settings call the connection it reads.
const CONNECTION_KEY: &str = "connection";
/// The warehouse connection key that chooses how SQLLoad's session loads.
pub(crate) const LOAD_METHOD_KEY: &str = "load_method";
/// The warehouse connection key naming the stage files sources load from in place.
pub(crate) const FILE_STAGE_KEY: &str = "file_stage";

/// The project text that runs the load into its target, its settings given the project's load `defaults` they don't set, reading only the connection it names and the ones its session's `load_method` and `file_stage` name, if any.
pub(crate) fn load_project_text(
    config: &ProjectConfiguration<'_, '_>,
    effective_vars: &Bound<'_, PyDict>,
    (load, settings, defaults): (&str, &Bound<'_, PyAny>, &toml::Table),
    (target, stages): (&LoadTarget, &[Option<String>]),
) -> PyResult<String> {
    let Some(toml::Value::Table(settings)) = toml_value(settings)? else {
        return Err(PyValueError::new_err(format!(
            "load '{load}' has no settings"
        )));
    };
    let settings: toml::Table = with_load_defaults(settings, defaults);
    let named: Option<String> = match settings.get(CONNECTION_KEY) {
        Some(toml::Value::String(name)) => Some(name.clone()),
        _ => None,
    };
    let connections = load_connections(
        config,
        effective_vars,
        (named.as_deref(), stages),
        Some(&target.name),
    )?;
    run_project_text(Some((load, settings)), connections, target).map_err(PyValueError::new_err)
}

/// The source connection a load reads, `named`, and the ones its session's stages name, `stages`, as `target` overrides them, as SQLLoad's `[connections]`.
pub(crate) fn load_connections(
    config: &ProjectConfiguration<'_, '_>,
    effective_vars: &Bound<'_, PyDict>,
    (named, stages): (Option<&str>, &[Option<String>]),
    target: Option<&str>,
) -> PyResult<toml::Table> {
    let mut connections = named_connection(config, effective_vars, (named, target))?;
    for stage in stages {
        connections.extend(named_connection(
            config,
            effective_vars,
            (stage.as_deref(), target),
        )?);
    }
    Ok(connections)
}

/// The connection the load session's `key` (`load_method` or `file_stage`) names, whose keys SQLLoad uses on that stage; `None` when it names none. The session opens `loader_connection_config` when set, else `connection_config`.
pub(crate) fn stage_connection(
    (connection_config, loader_connection_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    key: &str,
) -> PyResult<Option<String>> {
    let config = match loader_connection_config.is_none() {
        true => connection_config,
        false => loader_connection_config,
    };
    let Ok(config) = config.cast::<PyDict>() else {
        return Ok(None);
    };
    let Some(method) = config.get_item(key)? else {
        return Ok(None);
    };
    let Ok(method) = method.cast::<PyDict>() else {
        return Ok(None);
    };
    match method.get_item(CONNECTION_KEY)? {
        Some(name) => optional_text(&name),
        None => Ok(None),
    }
}

/// The source connection `name` as `target` overrides it, its templates expanded with the project's vars, as SQLLoad's `[connections]`; empty without one. A template that reads a missing value, or expands to one SQLLoad refuses, fails naming the setting and the template.
pub(crate) fn named_connection(
    config: &ProjectConfiguration<'_, '_>,
    effective_vars: &Bound<'_, PyDict>,
    (name, target): (Option<&str>, Option<&str>),
) -> PyResult<toml::Table> {
    let py: Python<'_> = config.project_dir.py();
    let mut connections = toml::Table::new();
    let Some(name) = name else {
        return Ok(connections);
    };
    let roles: ConnectionRoles = target_connection_roles(config, target)?;
    let Some(connection) = roles.sources.into_iter().find(|source| source.name == name) else {
        return Ok(connections);
    };
    let mut settings = toml::Table::new();
    let mut templated: Vec<TemplatedSetting> = Vec::new();
    for (key, value) in connection.settings {
        let templates: Vec<String> = template_texts(&value);
        if templates.is_empty() {
            settings.insert(key, value);
            continue;
        }
        let authored: serde_json::Value = serde_json::to_value(&value)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let expanded: Bound<'_, PyAny> = expanded_template_data(
            &json_value_to_python(py, &authored)?,
            (effective_vars, &PyDict::new(py)),
            (CONNECTION_TEMPLATES, &format!("connections.{name}.{key}")),
        )?;
        templated.extend(templates.into_iter().map(|template| TemplatedSetting {
            connection: name.to_owned(),
            key: key.clone(),
            template,
            resolved: true,
        }));
        if let Some(expanded) = toml_value(&expanded)? {
            settings.insert(key, expanded);
        }
    }
    connections.insert(name.to_owned(), toml::Value::Table(settings));
    source_connections(connections.clone(), &templated).map_err(PyValueError::new_err)?;
    Ok(connections)
}
