//! The sinks a plan delivers on the build's target, each as the SQLLoad project the compile check reads.

use std::collections::{BTreeMap, HashMap};

use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyDict;
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;
use sqlbuild_load::model_sinks::constants::{DESTINATION_KEYS, MODEL_SESSION};
use sqlbuild_load::model_sinks::main::check_model_sink::check_model_sink;
use sqlbuild_load::model_sinks::main::duckdb_destination::duckdb_destination;
use sqlbuild_load::model_sinks::main::sink_project::sink_project;
use sqlbuild_load::model_sinks::models::ModelSinkDeclaration;
use sqlbuild_python_base::boundary::main::json_value_to_python::json_value_to_python;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::load_projects::named_connection;
use crate::compile_driver::_helpers::model_sinks::{
    SINK_CONNECTION_KEY, header_sinks, model_warehouse, place_label, sink_declaration,
};
use crate::compile_driver::main::configured_target_sinks::configured_target_sinks;
use crate::compile_driver::models::{ProjectConfiguration, SinkDelivery, TargetSink};
use crate::discovery::models::{ModelFileTexts, NativeModelFile};

/// The `<model>.<sink>` name of each sink `plan` delivers, by its model and sink: those it gives no reason not to.
pub(crate) fn delivering_sinks(
    plan: &Bound<'_, PyAny>,
) -> PyResult<HashMap<(String, String), String>> {
    let mut planned: HashMap<(String, String), String> = HashMap::new();
    for entry in native_field(plan, "sink_entries")?.try_iter()? {
        let entry: Bound<'_, PyAny> = entry?;
        if native_field(&entry, "reason")?.is_none() {
            planned.insert(
                (
                    native_field(&entry, "model")?.extract()?,
                    native_field(&entry, "sink")?.extract()?,
                ),
                native_field(&entry, "name")?.extract()?,
            );
        }
    }
    Ok(planned)
}

/// The target keys `target` gives each sink it configures and leaves on.
pub(crate) fn target_sink_keys(
    config: &ProjectConfiguration<'_, '_>,
    target: &str,
) -> PyResult<BTreeMap<String, toml::Table>> {
    Ok(
        configured_target_sinks((config.project_config, config.local_config))?
            .remove(target)
            .map(|sinks| sinks.sinks)
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, sink)| sink.enabled)
            .map(|(name, TargetSink { settings, .. })| (name, settings))
            .collect(),
    )
}

/// Each sink `model`, a model file, lists that is in `planned`, as SQLLoad checks it, with its node name.
pub(crate) fn planned_declarations(
    config: &ProjectConfiguration<'_, '_>,
    model: &Bound<'_, PyAny>,
    planned: &HashMap<(String, String), String>,
) -> PyResult<Vec<(ModelSinkDeclaration, String)>> {
    let entries: Vec<toml::Table> = header_sinks(model)?;
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let ModelFileTexts {
        name,
        relative_path,
        ..
    } = model
        .cast::<NativeModelFile>()?
        .get()
        .path_texts(model.py())?;
    let warehouse = model_warehouse(config, (&name, &relative_path))?;
    Ok(entries
        .into_iter()
        .filter_map(|settings| sink_declaration(&name, settings, warehouse))
        .filter_map(|(declaration, _)| {
            let node: &String = planned.get(&(name.clone(), declaration.sink.clone()))?;
            Some((declaration, node.clone()))
        })
        .collect())
}

/// `sink` on `target` with its target `keys`, reading `relation`: its SQLLoad project, through its connection with the templates expanded, the session it reads through, the table or folder SQLLoad resolves it to, and the DuckDB or MotherDuck connection it writes into through a session of the connection's name.
pub(crate) fn sink_delivery(
    config: &ProjectConfiguration<'_, '_>,
    effective_vars: &Bound<'_, PyDict>,
    (sink, keys, target): (ModelSinkDeclaration, &toml::Table, &str),
    relation: &str,
) -> PyResult<SinkDelivery> {
    let connections: toml::Table = named_connection(
        config,
        effective_vars,
        (
            keys.get(SINK_CONNECTION_KEY).and_then(toml::Value::as_str),
            Some(target),
        ),
    )?;
    let sink = ModelSinkDeclaration {
        target: target.to_owned(),
        target_keys: keys.clone(),
        ..sink
    };
    let text: String = sink_project(&connections, &sink, &format!("SELECT * FROM {relation}"))
        .map_err(PyValueError::new_err)?;
    let places: Vec<String> = check_model_sink(&connections, &sink)
        .map_err(PyValueError::new_err)?
        .iter()
        .map(|found| place_label(&found.place))
        .collect();
    let opened: Option<(String, String, toml::Table)> = duckdb_destination(&connections, &sink)
        .map(|(name, _)| {
            let mut settings: toml::Table = connections
                .get(&name)
                .and_then(toml::Value::as_table)
                .cloned()
                .unwrap_or_default();
            let kind: String = settings
                .remove(CONNECTION_KIND_KEY)
                .and_then(|kind| kind.as_str().map(str::to_owned))
                .unwrap_or_default();
            settings.retain(|key, _| DESTINATION_KEYS.contains(&key));
            (name, kind, settings)
        });
    Ok(SinkDelivery {
        project: text,
        session: MODEL_SESSION,
        destination: places.join(", "),
        opened,
    })
}

/// `delivery` as the build reads it, `(project, session, destination, opened)`, with `opened` as `(session, kind, config)`, its config as `connection_config` resolves the connection's kind and settings, or `None`.
pub(crate) fn delivery_record<'py>(
    py: Python<'py>,
    delivery: SinkDelivery,
    connection_config: impl Fn(&str, &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let opened: Bound<'py, PyAny> = match delivery.opened {
        Some((name, kind, settings)) => {
            let settings: serde_json::Value = serde_json::to_value(&settings)
                .map_err(|error| PyValueError::new_err(error.to_string()))?;
            let settings: Bound<'py, PyAny> = json_value_to_python(py, &settings)?;
            let config: Bound<'py, PyAny> = connection_config(&kind, &settings)?;
            (name, kind, config).into_bound_py_any(py)?
        }
        None => py.None().into_bound(py),
    };
    (
        delivery.project,
        delivery.session,
        delivery.destination,
        opened,
    )
        .into_bound_py_any(py)
}
