//! The name a warehouse stores for a column a model names.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::main::ignores_identifier_case::ignores_identifier_case;
use crate::analysis_route::models::AnalysisRoute;

/// The column name `dialect` stores for `name`: folded as the dialect folds names it compares exactly, else as written.
#[must_use]
pub fn stored_column_name(dialect: Option<&str>, name: &str, quoted: bool) -> String {
    let AnalysisRoute::Native(native) = analysis_route(dialect) else {
        return name.to_owned();
    };
    if ignores_identifier_case(dialect) {
        return name.to_owned();
    }
    native.profile().resolved_identifier(name, quoted)
}
