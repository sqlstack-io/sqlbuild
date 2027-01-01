//! Findings about a rules setting, placed where the project's configuration wrote it.

use crate::models::{Fault, RuleMetadata};
use sqlbuild_config::project_files::main::project_document::project_document;
use sqlbuild_config::project_files::models::{CombinedProject, ConfigOrigin};
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use std::path::Path;

/// The project in `project_dir` joined with its configuration folder, read once for all of a rule's setting findings.
pub(in crate::rules::_helpers) fn written_settings(project_dir: &str) -> Option<CombinedProject> {
    let Ok(project) = project_document(Path::new(project_dir)) else {
        return None;
    };
    Some(project)
}

/// A finding on the setting at `key`, in the folder file and line that wrote it, else the project file.
pub(in crate::rules::_helpers) fn setting_fault(
    (project, rule): (Option<&CombinedProject>, &RuleMetadata),
    key: &[&str],
    message: String,
    remediation: String,
) -> Fault {
    let written: Option<&ConfigOrigin> = project.and_then(|project| project.origin_of(key));
    let (path, line) = written.map_or_else(
        || (PROJECT_CONFIG_FILENAME.to_owned(), 1),
        |origin| (origin.file.clone(), u64::try_from(origin.line).unwrap_or(1)),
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
