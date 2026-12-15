//! The build-wide settings a frozen run applies, as its worker builds with them.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::runs::_helpers::lifecycle::pinned_jobs::build_settings;
use crate::runs::models::RunRequest;

/// The build-wide settings `request` applies: the command line's over its pinned jobs', their variables merged by name.
#[must_use]
pub fn applied_build_settings(request: &RunRequest) -> BTreeMap<String, Value> {
    build_settings((&request.settings, &request.job_settings))
}
