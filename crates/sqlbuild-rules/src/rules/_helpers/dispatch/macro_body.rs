//! Preserve argument expressions and character positions while making a macro body parseable.

use crate::lint_text::errors::LintTextError;
use crate::lint_text::main::neutralize_interpolation::neutralize_interpolation;
use crate::lint_text::main::neutralize_sql_macro_parameters::neutralize_sql_macro_parameters;
use sqlbuild_analysis::sql_macros::models::SqlMacroDefinition;
use sqlbuild_sqltext::sql_scan::main::non_code_end::non_code_end;
use sqlbuild_sqltext::sql_scan::main::quote_policy::quote_policy;

/// Treat nested macros as ordinary calls so the parser sees comparisons inside their arguments.
pub(crate) fn neutralize_sql_macro_body(
    definition: &SqlMacroDefinition,
    dialect: &str,
) -> Result<String, LintTextError> {
    let body = &definition.body;
    let mut calls = body.clone();
    let policy = quote_policy(dialect);
    let mut start = 0;
    while start < body.len() {
        match non_code_end(body.as_bytes(), start, policy) {
            Ok(Some(end)) => start = end,
            Ok(None) if body.as_bytes()[start..].starts_with(b"@sql.") => {
                calls.replace_range(start..start + 5, "_sql_");
                start += 5;
            }
            Ok(None) => start += 1,
            Err(_) => break,
        }
    }
    let mut masked: Vec<char> = calls.chars().collect();
    let parameters = neutralize_sql_macro_parameters(body, &definition.parameters);
    let references = neutralize_interpolation(&calls, dialect, false)?;
    for site in parameters.sites.iter().chain(&references.sites) {
        masked[site.original_start..site.original_end].fill('_');
    }
    Ok(masked.into_iter().collect())
}
