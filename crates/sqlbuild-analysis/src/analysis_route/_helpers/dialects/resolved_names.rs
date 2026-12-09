//! Whether two names, each read quoted or unquoted, resolve to the same warehouse object.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

/// Whether `left` and `right`, each resolved as its flag says it is written, name one object in `dialect`; exact without its native module.
pub(crate) fn same_resolved_name(
    dialect: Option<&str>,
    (left, left_quoted): (&str, bool),
    (right, right_quoted): (&str, bool),
) -> bool {
    let AnalysisRoute::Native(native) = analysis_route(dialect) else {
        return left == right;
    };
    let profile = native.profile();
    profile.same_identifier(
        &profile.resolved_identifier(left, left_quoted),
        &profile.resolved_identifier(right, right_quoted),
    )
}
