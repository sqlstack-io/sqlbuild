//! The declared jobs less the settings the command line gives, which replace theirs.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;

use crate::job_settings::constants::{GIVEN_VARIABLE_PREFIX, VARS_SETTING};
use crate::job_settings::models::DeclaredRun;

/// `declared` with each setting named in `given` removed from every job, so it never conflicts; a given variable removes only that variable from a job's `vars`.
#[must_use]
pub(crate) fn without_given_settings(
    mut declared: BTreeMap<String, DeclaredRun>,
    given: &BTreeSet<String>,
) -> BTreeMap<String, DeclaredRun> {
    for run in declared.values_mut() {
        if let DeclaredRun::Job { settings, .. } = run {
            settings.retain(|setting, _| !given.contains(setting));
            if let Some(Json::Object(vars)) = settings.get_mut(VARS_SETTING) {
                let set: usize = vars.len();
                vars.retain(|name, _| !given.contains(&format!("{GIVEN_VARIABLE_PREFIX}{name}")));
                if vars.is_empty() && set > 0 {
                    settings.remove(VARS_SETTING);
                }
            }
        }
    }
    declared
}
