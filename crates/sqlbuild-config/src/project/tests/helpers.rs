use crate::project::errors::{ConfigFailure, FailureClass, LoadFailure, MessagePiece};
use crate::project::main::load_local_config::load_local_config;
use crate::project::main::load_project_config::load_project_config;
use crate::project::models::{ConfigFile, ConfigPaths};
use tempfile::TempDir;

/// A project directory with `project` and `local` files, and its config paths.
pub(super) fn project_directory(project: &str, local: &str) -> (TempDir, ConfigPaths) {
    let directory = TempDir::new().expect("temporary directory");
    std::fs::write(directory.path().join("sqlbuild_project.toml"), project).expect("project");
    std::fs::write(directory.path().join("sqlbuild_local.toml"), local).expect("local");
    let paths = ConfigPaths {
        project: directory.path().join("sqlbuild_project.toml"),
        local: directory.path().join("sqlbuild_local.toml"),
    };
    (directory, paths)
}

/// The first rejection of loading both files, if any.
pub(super) fn first_failure(paths: &ConfigPaths) -> Option<ConfigFailure> {
    [
        load_project_config(paths).err(),
        load_local_config(paths).err(),
    ]
    .into_iter()
    .flatten()
    .find_map(LoadFailure::into_config_failure)
}

/// The first rejection of the project or local file, its key path left out.
pub(super) fn first_refusal(paths: &ConfigPaths) -> Option<ConfigFailure> {
    first_failure(paths).map(|failure| ConfigFailure {
        key: Vec::new(),
        ..failure
    })
}

/// A rejection whose message starts with the path of `file` and the line it names.
pub(super) fn failure_at(
    (file, line): (ConfigFile, usize),
    text: &str,
    help: Option<&str>,
) -> Option<ConfigFailure> {
    Some(ConfigFailure {
        message: vec![
            MessagePiece::File(file),
            MessagePiece::Text(format!(":{line} {text}")),
        ],
        help: help.map(str::to_owned),
        class: FailureClass::ProjectConfig,
        key: Vec::new(),
    })
}

/// A project directory like `project_directory`, with each of `files` written below it.
pub(super) fn folder_project(project: &str, files: &[(&str, &str)]) -> (TempDir, ConfigPaths) {
    let (directory, paths) = project_directory(project, "");
    for (path, text) in files {
        let full = directory.path().join(path);
        std::fs::create_dir_all(full.parent().expect("a parent folder")).expect("folders");
        std::fs::write(full, text).expect("folder file");
    }
    (directory, paths)
}
