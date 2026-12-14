//! A command that names a job and selects from a past run can't start from both when they set something differently.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;

use crate::argv::main::setting_flags::setting_flags;
use crate::run_selectors::_helpers::job_conflict::{agrees, is_cursor, keeps_window};

/// Refuses a `verb` command whose past run `run_id` would give it `inherited` settings that a job it names sets to another value, in `jobs`, each named job's settings the command line leaves to it; it names each such setting's flag but not the values. A cursor window counts as one setting, so a job windowed by other cursor flags than the run's disagrees with it. Settings only one side gives, and values they agree on, are fine.
pub fn inherited_job_conflict(
    (verb, run_id): (&str, &str),
    inherited: &BTreeMap<String, Json>,
    jobs: &BTreeMap<String, BTreeMap<String, Json>>,
) -> Result<(), String> {
    let mut conflicting: BTreeSet<&String> = BTreeSet::new();
    for settings in jobs.values() {
        let window_kept: bool = keeps_window(settings, inherited);
        for (name, value) in inherited {
            let differs: bool = if is_cursor(name) {
                !window_kept
            } else {
                settings
                    .get(name)
                    .is_some_and(|job| !agrees(name, job, value))
            };
            if differs {
                conflicting.insert(name);
            }
        }
    }
    if conflicting.is_empty() {
        return Ok(());
    }
    let flags: BTreeMap<String, String> = setting_flags(verb)?;
    let named: BTreeSet<String> = conflicting
        .into_iter()
        .map(|name| flags.get(name).unwrap_or(name).clone())
        .collect();
    let pronoun: &str = if named.len() == 1 { "it" } else { "them" };
    Err(format!(
        "this command names a job and selects from run {run_id}, which set {} differently from the job, so it can't start from both; give {pronoun} yourself to choose, or pass --no-inherit to use only the job's settings and this command's flags",
        named.into_iter().collect::<Vec<String>>().join(", "),
    ))
}
