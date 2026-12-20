use std::ffi::OsString;
use std::path::{Path, PathBuf};

use dagnet_cli::launcher::main::launch_digest::launch_digest;
use dagnet_cli::launcher::models::LaunchContext;
use sqlbuild_core::process_environment::main::environment_vars_os::environment_vars_os;

use crate::launcher::constants::{
    LAUNCH_KEY_DOMAIN, PROGRAM_VERSION, PROJECT_DIR_ABBREVIATION_PREFIXES, PROJECT_DIR_OPTIONS,
};
use dagnet_cli::replay::constants::{LAUNCH_RECORD_DIRECTORY, LAUNCH_RECORD_SUFFIX};

/// The digest of the program, its Python handoff, arguments, directory, environment and terminals.
pub(crate) fn launch_key(
    program: &Path,
    python_cli: &Path,
    arguments: &[OsString],
    cwd: &Path,
) -> String {
    launch_digest(
        &LaunchContext {
            domain: LAUNCH_KEY_DOMAIN,
            version: PROGRAM_VERSION,
            program,
            python_cli,
        },
        environment_vars_os(),
        arguments,
        cwd,
    )
}

/// The project directory the arguments name, or `None` when argparse might read them otherwise.
fn named_project_dir(arguments: &[OsString]) -> Option<Option<OsString>> {
    let mut named: Option<OsString> = None;
    let mut index = 0;
    while index < arguments.len() {
        let text = arguments[index].to_string_lossy();
        if PROJECT_DIR_OPTIONS.contains(&text.as_ref()) {
            named = Some(arguments.get(index + 1)?.clone());
            index += 2;
            continue;
        }
        if let Some((option, value)) = text.split_once('=')
            && PROJECT_DIR_OPTIONS.contains(&option)
        {
            named = Some(OsString::from(value));
        } else if PROJECT_DIR_ABBREVIATION_PREFIXES
            .iter()
            .any(|prefix| text.starts_with(prefix))
        {
            return None;
        }
        index += 1;
    }
    Some(named)
}

/// Where the Python CLI keeps this invocation's launch record, if the project directory is plain.
pub(crate) fn launch_record_path(arguments: &[OsString], cwd: &Path, key: &str) -> Option<PathBuf> {
    let project = match named_project_dir(arguments)? {
        Some(named) => cwd.join(named),
        None => cwd.to_path_buf(),
    };
    let mut path = project;
    for part in LAUNCH_RECORD_DIRECTORY {
        path.push(part);
    }
    path.push(format!("{key}{LAUNCH_RECORD_SUFFIX}"));
    Some(path)
}
