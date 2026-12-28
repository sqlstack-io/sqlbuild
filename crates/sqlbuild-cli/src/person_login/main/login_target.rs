//! The target whose consent `sqb login` and `sqb logout` read for a plain-HTTP server: the one the project's other commands use, so `sqlbuild_local.toml`'s `target` counts.

use std::path::Path;

use crate::native_commands::main::effective_target::effective_target;

/// The effective target of the nearest project at or above `directory`; `None` outside a project or when nothing selects one, and an error when its configuration is invalid or names an unknown target.
pub(crate) fn login_target(directory: &Path) -> Result<Option<String>, String> {
    match directory
        .ancestors()
        .find(|parent| parent.join("sqlbuild_project.toml").is_file())
    {
        Some(project) => effective_target(project, None),
        None => Ok(None),
    }
}
