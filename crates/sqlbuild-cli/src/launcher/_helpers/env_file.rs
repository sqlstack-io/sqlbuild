//! Load the project's env file once, before anything reads the environment or starts a child.

use sqlbuild_core::process_environment::main::state_project_dir::state_project_dir;
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;

use dagnet_project::env_file::errors::EnvFileError;
use dagnet_project::env_file::models::EnvFileChoice;
use sqlbuild_config::env_file::main::load_env_file::load_env_file;
use sqlbuild_core::process_environment::constants::{ENV_FILE_ERROR_VARIABLE, RUN_TOKEN_VARIABLE};
use sqlbuild_core::process_environment::main::env_file_marker::env_file_marker;
use sqlbuild_core::process_environment::main::environment_var_os::environment_var_os;
use sqlbuild_core::process_environment::main::install_environment_overlay::install_environment_overlay;
use sqlbuild_core::process_environment::models::EnvironmentOverlay;
use sqlbuild_recall::settings::constants::WAREHOUSE_BACKEND;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StorePurpose};

use crate::argv::main::command_project_and_target::command_project_and_target;
use crate::argv::models::CommandProject;
use crate::dispatch::constants::RECALL_COMMAND_NAME;
use crate::native_commands::main::effective_target::effective_target;

/// Exit code when the configured env file cannot be loaded, as for other configuration errors.
const ENV_FILE_FAILURE_EXIT_CODE: i32 = 1;

/// What the arguments name before the command runs, `None` when they are not Unicode or do not parse.
fn command_line_project(arguments: &[OsString]) -> Option<CommandProject> {
    let mut texts: Vec<String> = Vec::new();
    for argument in arguments {
        texts.push(argument.to_str()?.to_owned());
    }
    command_project_and_target(&texts)
}

/// Whether this process inherited the load of the same project and target from its parent.
fn inherited(project_dir: &Path, target: Option<&str>) -> bool {
    let Some(marker) = env_file_marker() else {
        return false;
    };
    let canonical = project_dir
        .canonicalize()
        .unwrap_or_else(|_| project_dir.to_path_buf());
    Path::new(&marker.project_dir) == canonical && marker.target.as_deref() == target
}

/// The `sqb recall` backend the command reads, `None` for every other command.
fn recall_backend(command: &CommandProject) -> Option<&str> {
    (command.command.as_deref() == Some(RECALL_COMMAND_NAME))
        .then_some(command.recall_backend.as_deref())
        .flatten()
}

/// Warn once when the Recall read connection needs a variable the missing env file would have set.
fn warn_if_recall_variable_unset(
    project_dir: &Path,
    selected: Option<String>,
    choice: &EnvFileChoice,
) {
    let request = SettingsRequest {
        project_dir: project_dir.to_path_buf(),
        selected_target: selected,
        purpose: StorePurpose::Read,
    };
    if let Err(error) = resolve_recall_settings(&request)
        && let Some(name) = error.unset_variable
    {
        let _ = writeln!(
            std::io::stderr(),
            "warning: env file {} does not exist (set by {}), so {name}, which the Recall read \
             connection uses, is unset",
            choice.display,
            choice.setting
        );
    }
}

/// Load the env file the project and target choose once per process tree; `Err` is the exit code after reporting why not, except in a run worker, which records why for the run, and a `sqb recall` store read, which resolves none of the target's secrets.
pub(crate) fn load_project_env_file(arguments: &[OsString]) -> Result<(), i32> {
    let Some(command) = command_line_project(arguments) else {
        return Ok(());
    };
    if command.command.as_deref() == Some(crate::launcher::constants::PUBLISH_COMMAND) {
        return Ok(());
    }
    let backend: Option<&str> = recall_backend(&command);
    let Ok(cwd) = std::env::current_dir() else {
        return Ok(());
    };
    let project_dir = state_project_dir(
        &command
            .project_dir
            .as_ref()
            .map_or_else(|| cwd.clone(), |named| cwd.join(named)),
    );
    if !project_dir
        .join(sqlbuild_core::constants::PROJECT_CONFIG_FILENAME)
        .is_file()
    {
        return Ok(());
    }
    let Ok(target) = effective_target(&project_dir, command.target.clone()) else {
        return Ok(());
    };
    if inherited(&project_dir, target.as_deref()) {
        return Ok(());
    }
    match load_env_file(&project_dir, target.as_deref()) {
        Ok(None) => Ok(()),
        Ok(Some(load)) => {
            if let Some(warning) = &load.warning {
                let _ = writeln!(std::io::stderr(), "warning: {warning}");
            }
            for line in load.differing_lines() {
                let _ = writeln!(std::io::stderr(), "{line}");
            }
            install_environment_overlay(load.overlay);
            Ok(())
        }
        Err(EnvFileError::Missing { choice })
            if backend.is_some_and(|backend| backend != WAREHOUSE_BACKEND) =>
        {
            warn_if_recall_variable_unset(&project_dir, command.target.clone(), &choice);
            Ok(())
        }
        Err(error) => {
            let _ = writeln!(
                std::io::stderr(),
                "error: {}\n  = help: {}",
                error.message(),
                error.help(sqlbuild_core::constants::PROJECT_CONFIG_FILENAME)
            );
            if backend == Some(WAREHOUSE_BACKEND) {
                let _ = writeln!(
                    std::io::stderr(),
                    "  = help: to read this target's state tables with your own login, add a \
                     target in sqlbuild_local.toml with your connection and its schema, and pass \
                     it to --target"
                );
            }
            if environment_var_os(RUN_TOKEN_VARIABLE).is_none() {
                return Err(ENV_FILE_FAILURE_EXIT_CODE);
            }
            install_environment_overlay(EnvironmentOverlay {
                set: vec![(
                    OsString::from(ENV_FILE_ERROR_VARIABLE),
                    OsString::from(error.message()),
                )],
                remove: Vec::new(),
            });
            Ok(())
        }
    }
}
