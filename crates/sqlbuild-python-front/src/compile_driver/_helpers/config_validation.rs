//! Validate loaded project and local configuration before discovery reads project files.

use crate::compile_driver::main::session_warehouse_support::session_warehouse_support;
use crate::compile_driver::models::ProjectConfiguration;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyBool, PyString, PyTuple};
use sqlbuild_config::command_connection::errors::CommandConnectionError;
use sqlbuild_config::project::constants::WAREHOUSE_GROUP_KEYS;
use sqlbuild_config::project::main::unsupported_target_warehouse::unsupported_target_warehouse;
use sqlbuild_python_base::records::main::construct::new_error::new_error;

use crate::contracts::main::configured_target_names::configured_target_names;
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use crate::contracts::main::resolve_target_config::resolve_target_config;
use crate::contracts::main::target_connection_problem::target_connection_problem;
use crate::contracts::main::target_group_warehouse::target_group_warehouse;
use crate::contracts::main::target_warehouse_names::target_warehouse_names;
use crate::discovery::main::project::resolve_config_file_path::resolve_config_file_path;
use crate::discovery::main::project::validate_local_sql_analysis::validate_local_sql_analysis;
use pyo3::IntoPyObjectExt;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_python_base::records::main::construct::error_class::error_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;
const LOCAL_CONFIG_FILENAME: &str = "sqlbuild_local.toml";
const SQL_ANALYSIS_KEY: &str = "sql_analysis";

/// What each command group's warehouse runs, as a hint names it.
const GROUP_WORK: [(&str, &str); 3] = [
    ("build", "builds"),
    ("query", "queries"),
    ("sync", "location syncs"),
];

fn project_config_error(py: Python<'_>, message: &str, help: Option<&str>) -> PyErr {
    new_error(py, ErrorId::ProjectConfig, message, (None, help))
}

/// The target names of one configuration's `targets` mapping.
fn target_names(config: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    native_field(config, "targets")?
        .try_iter()?
        .map(|name| name?.extract())
        .collect()
}

/// Reject a local SQL analysis opt-out the project forbids.
pub(crate) fn reject_local_sql_analysis_opt_out(
    config: &ProjectConfiguration<'_, '_>,
) -> PyResult<()> {
    let py: Python<'_> = config.project_dir.py();
    let local_settings: Bound<'_, PyAny> = native_field(config.local_config, "settings")?;
    let flags: Bound<'_, PyTuple> = PyTuple::new(
        py,
        [
            native_field(config.project_config, "settings")?.getattr("require_sql_analysis")?,
            native_field(config.local_config, "setting_overrides")?
                .contains(SQL_ANALYSIS_KEY)
                .map(|overridden| PyBool::new(py, overridden).to_owned().into_any())?,
            native_field(&local_settings, SQL_ANALYSIS_KEY)?,
        ],
    )?;
    validate_local_sql_analysis(py, config.project_dir, flags.extract()?)
}

/// The first target, by name, that names a warehouse or sets a command group's: its section, key and value.
fn first_configured_group(config: &Bound<'_, PyAny>) -> PyResult<Option<(String, String, String)>> {
    let targets: Bound<'_, PyAny> = native_field(config, "targets")?;
    let mut names: Vec<String> = target_names(config)?;
    names.sort();
    for name in names {
        let target: Bound<'_, PyAny> = targets.get_item(&name)?;
        let named: std::collections::BTreeMap<String, String> =
            native_field(&target, "warehouses")?.extract()?;
        if let Some((key, value)) = named.into_iter().next() {
            return Ok(Some((format!("targets.{name}.warehouses"), key, value)));
        }
        for key in WAREHOUSE_GROUP_KEYS {
            let value: Bound<'_, PyAny> = native_field(&target, key)?;
            if !value.is_none() {
                return Ok(Some((
                    format!("targets.{name}"),
                    key.to_owned(),
                    value.extract()?,
                )));
            }
        }
    }
    Ok(None)
}

fn reject_group(
    py: Python<'_>,
    (local, adapter_name): (bool, &Bound<'_, PyAny>),
    project_dir: &Bound<'_, PyAny>,
    (section, key, value): (String, String, String),
) -> PyErr {
    let raised = (|| -> PyResult<PyErr> {
        let file_path: String = resolve_config_file_path(py, project_dir, local)?
            .str()?
            .extract()?;
        let file_name: &str = if local {
            LOCAL_CONFIG_FILENAME
        } else {
            PROJECT_CONFIG_FILENAME
        };
        let (message, help) = unsupported_target_warehouse(
            (&file_path, file_name),
            &adapter_name.extract::<String>()?,
            (&section, &key, &value),
        );
        Ok(project_config_error(py, &message, Some(&help)))
    })();
    raised.unwrap_or_else(|failure| failure)
}

/// Reject command-group warehouses under adapters without a session warehouse.
pub(crate) fn reject_unsupported_target_warehouses(
    config: &ProjectConfiguration<'_, '_>,
) -> PyResult<()> {
    let py: Python<'_> = config.project_dir.py();
    if let Some(group) = first_configured_group(config.project_config)? {
        let adapter_name: Bound<'_, PyAny> = native_field(config.project_config, "adapter")?;
        if !session_warehouse_support(py, &adapter_name, config.project_dir)? {
            return Err(reject_group(
                py,
                (false, &adapter_name),
                config.project_dir,
                group,
            ));
        }
    }
    let Some(group) = first_configured_group(config.local_config)? else {
        return Ok(());
    };
    let adapter_name: Bound<'_, PyAny> = resolve_effective_adapter_name(
        &config.project_config.clone(),
        &config.local_config.clone(),
    )
    .and_then(|value| value.into_bound_py_any(py))?;
    if session_warehouse_support(py, &adapter_name, config.project_dir)? {
        return Ok(());
    }
    Err(reject_group(
        py,
        (true, &adapter_name),
        config.project_dir,
        group,
    ))
}

/// Reject a target `<group>_warehouse` naming a warehouse its `[targets.<target>.warehouses]` does not define, or left unset beside a name called `<group>` (C261).
pub(crate) fn reject_unknown_group_warehouse_names(
    config: &ProjectConfiguration<'_, '_>,
) -> PyResult<()> {
    let py: Python<'_> = config.project_dir.py();
    let configs = (config.project_config, config.local_config);
    for target_name in configured_target_names(config.project_config, config.local_config)? {
        for key in WAREHOUSE_GROUP_KEYS {
            let group: &str = key.strip_suffix("_warehouse").unwrap_or(key);
            let chosen = target_group_warehouse(configs, (&target_name, group))?;
            if matches!(chosen, Ok(None))
                && target_warehouse_names(configs, &target_name)?.contains_key(group)
            {
                let work: &str = GROUP_WORK
                    .iter()
                    .find(|(name, _)| *name == group)
                    .map_or(group, |(_, work)| work);
                let message: String = format!(
                    "[targets.{target_name}.warehouses] defines `{group}`, but `{key}` is not set"
                );
                let help: String = format!(
                    "set `{key} = \"{group}\"` on [targets.{target_name}] to use it for {work}"
                );
                return Err(new_error(
                    py,
                    ErrorId::CliUser,
                    &message,
                    (Some("C261"), Some(&help)),
                ));
            }
            if let Err(error) = chosen {
                let (code, help) = match &error {
                    CommandConnectionError::User { code, help, .. } => (*code, help.as_deref()),
                    CommandConnectionError::ProjectConfig(_) => (None, None),
                };
                return Err(new_error(
                    py,
                    ErrorId::CliUser,
                    error.message(),
                    (code, help),
                ));
            }
        }
    }
    Ok(())
}

/// Resolve every configured target, or the top-level connection when there are none, so invalid connections fail discovery.
pub(crate) fn reject_invalid_target_connections(
    config: &ProjectConfiguration<'_, '_>,
) -> PyResult<()> {
    let py: Python<'_> = config.project_dir.py();
    let mut names: Vec<String> = target_names(config.project_config)?;
    names.extend(target_names(config.local_config)?);
    names.sort();
    names.dedup();
    if names.is_empty()
        && let Some(problem) =
            target_connection_problem((config.project_config, config.local_config), None)?
    {
        let config_path: Bound<'_, PyAny> = config.project_dir.div(PROJECT_CONFIG_FILENAME)?;
        let message: String = format!("{} {problem}", config_path.str()?);
        return Err(project_config_error(py, &message, None));
    }
    let spec_error: Bound<'_, PyAny> = error_class(py, ErrorId::SpecConfig)?;
    for name in names {
        let resolved: PyResult<Bound<'_, PyAny>> = resolve_target_config(
            py,
            config.project_config,
            config.local_config,
            PyString::new(py, &name).as_any(),
        );
        let error: PyErr = match resolved {
            Ok(resolved) => {
                let Some(problem) = target_connection_problem(
                    (config.project_config, config.local_config),
                    Some((&name, &resolved)),
                )?
                else {
                    continue;
                };
                let config_path: Bound<'_, PyAny> =
                    config.project_dir.div(PROJECT_CONFIG_FILENAME)?;
                let message: String = format!("{} {problem}", config_path.str()?);
                return Err(project_config_error(py, &message, None));
            }
            Err(error) => error,
        };
        if !error.is_instance(py, &spec_error) {
            return Err(error);
        }
        let config_path: Bound<'_, PyAny> = config.project_dir.div(PROJECT_CONFIG_FILENAME)?;
        let message: String = format!("{} {}", config_path.str()?, error.value(py).str()?);
        let raised: PyErr = project_config_error(py, &message, None);
        raised.set_cause(py, Some(error));
        return Err(raised);
    }
    Ok(())
}
