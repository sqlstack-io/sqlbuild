//! Whether a dialect treats names that differ only in case as one name, quoted or not.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::AnalysisRoute;

/// Whether `dialect` compares every identifier ignoring case; false without its native module.
#[must_use]
pub fn ignores_identifier_case(dialect: Option<&str>) -> bool {
    let AnalysisRoute::Native(native) = analysis_route(dialect) else {
        return false;
    };
    native.profile().same_identifier("a", "A")
}
