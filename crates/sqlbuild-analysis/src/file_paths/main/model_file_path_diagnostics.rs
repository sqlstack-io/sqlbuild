//! The P030 errors of one analysed model, without cleaning SQL that cannot name a file.

use std::borrow::Cow;

use crate::assembly::analysis_session::main::resolved_cleaned_sql::resolved_cleaned_sql;
use crate::assembly::analysis_session::models::ModelOutcome;
use crate::file_paths::_helpers::diagnostics::file_path_diagnostics;
use crate::file_paths::_helpers::prefilter::may_name_files;
use crate::file_paths::constants::FILE_PATH_DIALECTS;
use crate::semantic_validation::models::DiagnosticRow;

/// One P030 error per unspliceable file path in `outcome`'s cleaned SQL; deferred cleaning runs only for DuckDB and MotherDuck SQL that may name a file, with the placeholder text cleaning puts back.
pub fn model_file_path_diagnostics(
    dialect: &str,
    outcome: &ModelOutcome,
) -> Result<Vec<DiagnosticRow>, String> {
    if !FILE_PATH_DIALECTS.contains(&dialect) {
        return Ok(Vec::new());
    }
    if let Some(deferred) = outcome.deferred_cleaning.as_ref() {
        let text: Cow<'_, str> = if deferred.placeholders.is_empty() {
            Cow::Borrowed(&deferred.query_sql)
        } else {
            let mut joined: String = deferred.query_sql.clone();
            for (placeholder, value) in &deferred.placeholders {
                joined.push('\n');
                joined.push_str(placeholder);
                joined.push('\n');
                joined.push_str(value);
            }
            Cow::Owned(joined)
        };
        if !may_name_files(&text) {
            return Ok(Vec::new());
        }
    }
    Ok(file_path_diagnostics(
        dialect,
        &resolved_cleaned_sql(outcome)?,
    ))
}
