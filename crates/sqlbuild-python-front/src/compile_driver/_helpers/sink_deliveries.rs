//! The sinks a plan delivers on the build's target, each as the SQLLoad project the compile check reads.

use std::collections::{BTreeMap, HashMap};

use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyTuple};
use sqlbuild_config::effective::constants::CONNECTION_KIND_KEY;
use sqlbuild_load::model_sinks::constants::{DESTINATION_KEYS, MODEL_SESSION};
use sqlbuild_load::model_sinks::main::check_model_sink::check_model_sink;
use sqlbuild_load::model_sinks::main::duckdb_destination::duckdb_destination;
use sqlbuild_load::model_sinks::main::place_label::place_label;
use sqlbuild_load::model_sinks::main::sink_project::sink_project;
use sqlbuild_load::model_sinks::models::ModelSinkDeclaration;
use sqlbuild_python_base::boundary::main::json_value_to_python::json_value_to_python;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlload::loader::models::DestinationPlace;

use crate::compile_driver::_helpers::load_projects::named_connection;
use crate::compile_driver::_helpers::model_sinks::{
    SINK_CONNECTION_KEY, SINK_WRITE_STRATEGY_KEY, header_sinks, model_warehouse,
    reads_destination_cursor, sink_declaration,
};
use crate::compile_driver::main::configured_target_sinks::configured_target_sinks;
use crate::compile_driver::models::{ProjectConfiguration, SinkDelivery, TargetSink};
use crate::discovery::models::{ModelFileTexts, NativeModelFile};

/// Visit each sink `plan` delivers on `target` that the target configures, with the project's configuration, its effective vars, what `prepare` gives, and the sink's declaration, keys and node name; `prepare` runs once, only when a sink delivers.
pub(crate) fn each_planned_sink<'py, T>(
    (discovered, project, plan): (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &Bound<'py, PyAny>),
    target: &str,
    prepare: impl FnOnce() -> PyResult<T>,
    mut visit: impl FnMut(
        (&ProjectConfiguration<'_, 'py>, &Bound<'py, PyDict>, &T),
        (ModelSinkDeclaration, &toml::Table, String),
    ) -> PyResult<()>,
) -> PyResult<()> {
    let planned: HashMap<(String, String), String> = delivering_sinks(plan)?;
    if planned.is_empty() {
        return Ok(());
    }
    let (project_dir, project_config, local_config) = (
        native_field(discovered, "project_dir")?,
        native_field(discovered, "project_config")?,
        native_field(discovered, "local_config")?,
    );
    let config = ProjectConfiguration {
        project_dir: &project_dir,
        project_config: &project_config,
        local_config: &local_config,
    };
    let keys: BTreeMap<String, toml::Table> = target_sink_keys(&config, target)?;
    let effective_vars: Bound<'py, PyAny> = native_field(project, "effective_vars")?;
    let effective_vars: &Bound<'py, PyDict> = effective_vars.cast()?;
    let prepared: T = prepare()?;
    for model in native_field(discovered, "model_files")?.try_iter()? {
        for (sink, node) in planned_declarations(&config, &model?, &planned)? {
            let Some(keys) = keys.get(&sink.sink) else {
                continue;
            };
            visit((&config, effective_vars, &prepared), (sink, keys, node))?;
        }
    }
    Ok(())
}

/// The `<model>.<sink>` name of each sink `plan` delivers, by its model and sink: those it gives no reason not to.
fn delivering_sinks(plan: &Bound<'_, PyAny>) -> PyResult<HashMap<(String, String), String>> {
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
fn target_sink_keys(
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
fn planned_declarations(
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

/// `sink` on `target` with its target `keys`, as its privilege check reads it: `(connection, kind, settings, tables, write_strategy, cursor)`, the connection it writes through, that connection's kind and its other settings with the templates expanded, each warehouse table SQLLoad resolves it to as `(database, schema, table)`, the write strategy its model gives it, and whether it sets a `cursor_column`; `None` when it names no connection.
pub(crate) fn sink_writes<'py>(
    config: &ProjectConfiguration<'_, '_>,
    effective_vars: &Bound<'py, PyDict>,
    (sink, keys, target): (ModelSinkDeclaration, &toml::Table, &str),
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let py: Python<'py> = effective_vars.py();
    let Some(name) = keys.get(SINK_CONNECTION_KEY).and_then(toml::Value::as_str) else {
        return Ok(None);
    };
    let connections: toml::Table =
        named_connection(config, effective_vars, (Some(name), Some(target)))?;
    let mut settings: toml::Table = match connections.get(name) {
        Some(toml::Value::Table(settings)) => settings.clone(),
        _ => return Ok(None),
    };
    let kind: Option<toml::Value> = settings.remove(CONNECTION_KIND_KEY);
    let strategy: Option<String> = sink
        .settings
        .get(SINK_WRITE_STRATEGY_KEY)
        .and_then(toml::Value::as_str)
        .map(str::to_owned);
    let cursor: bool = reads_destination_cursor(&sink.settings);
    let sink = ModelSinkDeclaration {
        target: target.to_owned(),
        target_keys: keys.clone(),
        ..sink
    };
    let mut tables: Vec<Bound<'py, PyAny>> = Vec::new();
    for found in check_model_sink(&connections, &sink).map_err(PyValueError::new_err)? {
        if let DestinationPlace::Warehouse { table, .. } = found.place {
            tables.push((table.database, table.schema, table.table).into_bound_py_any(py)?);
        }
    }
    let settings: serde_json::Value = serde_json::to_value(&settings)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    Some(
        (
            name,
            kind.as_ref().and_then(toml::Value::as_str),
            json_value_to_python(py, &settings)?,
            PyTuple::new(py, tables)?,
            strategy,
            cursor,
        )
            .into_bound_py_any(py),
    )
    .transpose()
}
