//! Refuse a job whose `warehouse` setting names a warehouse a target it may run in does not define.

use dagnet_project::orchestration_files::models::FilePosition;
use pyo3::prelude::{PyResult, Python};
use serde_json::Value;
use sqlbuild_analysis::job_settings::constants::WAREHOUSE_SETTING;
use sqlbuild_config::command_connection::errors::CommandConnectionError;
use sqlbuild_config::command_connection::main::setting_named_warehouse::setting_named_warehouse;
use sqlbuild_discovery::orchestration_files::models::OrchestrationInventory;

use crate::compile_driver::main::session_warehouse_support::session_warehouse_support;
use crate::compile_driver::models::ProjectConfiguration;
use crate::contracts::main::configured_target_names::configured_target_names;
use crate::contracts::main::raised_connection_error::raised_connection_error;
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use crate::contracts::main::target_warehouse_names::target_warehouse_names;

/// C261 at the setting's file, line and column for the first job naming a warehouse that a target it may run in (its `targets`, or every target when it names none) does not define, whatever target the build selects; a target defining no names is checked too, unless the adapter has no warehouse to select, where the name is not applied.
pub fn reject_unknown_job_warehouses(
    config: &ProjectConfiguration<'_, '_>,
    inventory: &OrchestrationInventory,
) -> PyResult<()> {
    let py: Python<'_> = config.project_dir.py();
    let configs = (config.project_config, config.local_config);
    let targets = configured_target_names(config.project_config, config.local_config)?;
    let mut unnamed_checked: Option<bool> = None;
    for (path, job) in &inventory.jobs {
        let Some(Value::String(name)) = job.settings.get(WAREHOUSE_SETTING) else {
            continue;
        };
        let subject: String = format!("job {}", job.run.name.value);
        for target in &targets {
            if !job.run.targets.is_empty() && !job.run.targets.contains(target) {
                continue;
            }
            let names = target_warehouse_names(configs, target)?;
            if names.is_empty() {
                let checked: bool = match unnamed_checked {
                    Some(checked) => checked,
                    None => *unnamed_checked.insert(warehouse_selection(config)?),
                };
                if !checked {
                    continue;
                }
            }
            if let Err(error) = setting_named_warehouse(&subject, name, (target, &names)) {
                let FilePosition { line, column } = job.setting_positions[WAREHOUSE_SETTING];
                return Err(raised_connection_error(
                    py,
                    located(error, (path, line, column)),
                ));
            }
        }
    }
    Ok(())
}

/// Whether the project's effective adapter can select a warehouse.
fn warehouse_selection(config: &ProjectConfiguration<'_, '_>) -> PyResult<bool> {
    let adapter_name = resolve_effective_adapter_name(config.project_config, config.local_config)?;
    session_warehouse_support(config.project_dir.py(), &adapter_name, config.project_dir)
}

/// `error` with its message placed at `path:line:column`.
fn located(
    error: CommandConnectionError,
    (path, line, column): (&str, usize, usize),
) -> CommandConnectionError {
    match error {
        CommandConnectionError::User {
            code,
            message,
            help,
        } => CommandConnectionError::User {
            code,
            message: format!("{path}:{line}:{column}: {message}"),
            help,
        },
        other @ CommandConnectionError::ProjectConfig(_) => other,
    }
}
