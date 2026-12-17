//! The declared jobs less the settings the command line gives, which replace theirs.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;

use crate::job_settings::constants::{GIVEN_VARIABLE_PREFIX, VARS_SETTING};
use crate::job_settings::models::DeclaredRun;

/// `declared` with each setting named in `given` removed from every job, so it never conflicts; a given variable removes only that variable from a job's `vars`, and a job left with none, or declaring none, then sets no `vars`.
#[must_use]
pub(crate) fn without_given_settings(
    mut declared: BTreeMap<String, DeclaredRun>,
    given: &BTreeSet<String>,
) -> BTreeMap<String, DeclaredRun> {
    let gives_variables: bool = given
        .iter()
        .any(|name| name.starts_with(GIVEN_VARIABLE_PREFIX));
    for run in declared.values_mut() {
        if let DeclaredRun::Job { settings, .. } = run {
            settings.retain(|setting, _| !given.contains(setting));
            if let Some(Json::Object(vars)) = settings.get_mut(VARS_SETTING)
                && gives_variables
            {
                vars.retain(|name, _| !given.contains(&format!("{GIVEN_VARIABLE_PREFIX}{name}")));
                if vars.is_empty() {
                    settings.remove(VARS_SETTING);
                }
            }
        }
    }
    declared
}
