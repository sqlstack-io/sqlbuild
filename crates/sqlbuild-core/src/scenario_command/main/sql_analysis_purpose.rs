//! The purpose SQL analysis guidance names for local scenario runs.

/// The purpose a config file's SQL analysis guidance names for `sqb scenario test --run-on local`.
#[must_use]
pub fn sql_analysis_purpose() -> &'static str {
    "to run scenarios locally"
}
