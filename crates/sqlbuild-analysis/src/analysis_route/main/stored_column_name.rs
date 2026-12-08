//! The name a warehouse stores for a column a model names.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

/// The column name `dialect` stores for `name`: folded as the dialect folds names it compares exactly, else as written.
#[must_use]
pub fn stored_column_name(dialect: Option<&str>, name: &str, quoted: bool) -> String {
    let AnalysisRoute::Native(native) = analysis_route(dialect) else {
        return name.to_owned();
    };
    let profile = native.profile();
    if profile.same_identifier("a", "A") {
        return name.to_owned();
    }
    profile.resolved_identifier(name, quoted)
}
