//! The settings a frozen build's command line gave, as the server weighed them when it froze the build.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;

use crate::job_settings::constants::VARS_SETTING;
use crate::job_settings::main::given_setting_names::given_setting_names;

/// [`given_setting_names`] of `settings`, but `vars` whole when the jobs' build-wide settings the server froze with them hold no variables, as for a build frozen before variables merged by name, so no job variable applies that the server's checks did not see.
#[must_use]
pub fn frozen_given_settings(
    settings: &BTreeMap<String, Json>,
    job_settings: &BTreeMap<String, Json>,
) -> BTreeSet<String> {
    let mut given: BTreeSet<String> = given_setting_names(settings);
    if settings.contains_key(VARS_SETTING) && !job_settings.contains_key(VARS_SETTING) {
        given.insert(VARS_SETTING.to_owned());
    }
    given
}
