//! Findings about a rules setting, placed where the project's configuration wrote it.

use crate::models::{Fault, RuleMetadata};
use sqlbuild_config::project_files::main::project_document::project_document;
use sqlbuild_config::project_files::models::ConfigOrigin;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use std::path::Path;

/// A finding on the setting at `key`, in the folder file and line that wrote it, else the project file.
pub(in crate::rules::_helpers) fn setting_fault(
    (project_dir, rule): (&str, &RuleMetadata),
    key: &[&str],
    message: String,
    remediation: String,
) -> Fault {
    let written: Option<ConfigOrigin> = project_document(Path::new(project_dir))
        .map(|project| project.origin_of(key).cloned())
        .unwrap_or_default();
    let (path, line) = written.map_or_else(
        || (PROJECT_CONFIG_FILENAME.to_owned(), 1),
        |origin| (origin.file, u64::try_from(origin.line).unwrap_or(1)),
    );
    Fault {
        unevaluated: false,
        code: rule.code.clone(),
        path,
        line,
        column: 1,
        message,
        remediation,
    }
}
