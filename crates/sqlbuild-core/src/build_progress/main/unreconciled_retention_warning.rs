//! The build warning of retention the end-of-build convergence could not apply.

use crate::build_progress::constants::RETENTION_UNRECONCILED_CODE;

/// The `N013` code and what it means for the build; none without an error.
#[must_use]
pub fn unreconciled_retention_warning(error: Option<&str>) -> Option<(&'static str, String)> {
    let error: &str = error?;
    Some((
        RETENTION_UNRECONCILED_CODE,
        format!(
            "Retention settings were not converged after the build, so the next successful \
             build applies them: {error}"
        ),
    ))
}
