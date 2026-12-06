//! The build warning of fingerprints the end-of-build write could not record.

use crate::build_progress::constants::FINGERPRINTS_UNRECORDED_CODE;

/// The `N009` code and what it means for the `count` models rebuilt unchanged; none without an error.
#[must_use]
pub fn unrecorded_fingerprints_warning(
    count: i64,
    error: Option<&str>,
) -> Option<(&'static str, String)> {
    let error: &str = error?;
    let noun: &str = if count == 1 { "model" } else { "models" };
    Some((
        FINGERPRINTS_UNRECORDED_CODE,
        format!(
            "The fingerprints of {count} {noun} rebuilt unchanged were not recorded, so they \
             show as behind until the next build: {error}"
        ),
    ))
}
