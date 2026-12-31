//! The compile errors for file paths SQLBuild can't resolve from the project root.

use crate::binding_locations::constants::ERROR_SEVERITY;
use crate::file_paths::constants::{UNSPLICEABLE_FILE_PATH_CODE, UNSPLICEABLE_FILE_PATH_MESSAGE};
use crate::file_paths::main::file_path_sites::file_path_sites;
use crate::file_paths::models::FilePathSite;
use crate::semantic_validation::models::DiagnosticRow;

/// One P030 error per unspliceable file path in `sql`, at its character range.
#[must_use]
pub(crate) fn file_path_diagnostics(dialect: &str, sql: &str) -> Vec<DiagnosticRow> {
    file_path_sites(dialect, sql)
        .into_iter()
        .filter_map(|site| match site {
            FilePathSite::Unspliceable { start, end } => Some(DiagnosticRow {
                code: UNSPLICEABLE_FILE_PATH_CODE.to_owned(),
                message: UNSPLICEABLE_FILE_PATH_MESSAGE.to_owned(),
                line: None,
                column: None,
                start: Some(start),
                end: Some(end),
                severity: ERROR_SEVERITY.to_owned(),
            }),
            FilePathSite::Relative { .. } => None,
        })
        .collect()
}
