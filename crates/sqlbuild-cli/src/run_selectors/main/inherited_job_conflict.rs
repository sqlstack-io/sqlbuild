//! A command that names a job and selects from a past run can't start from both when they set something differently.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::adhoc::constants::VARS_DEST;
use crate::argv::_helpers::table::command_parser;

/// Whether a job's `name` = `job` still holds once a command starts from `run`: the same value, or, for `--vars`, which merge key by key, every var the job sets at the same value.
fn agrees(name: &str, job: &Json, run: &Json) -> bool {
    job == run
        || (name == VARS_DEST
            && job
                .as_object()
                .zip(run.as_object())
                .is_some_and(|(job, run)| {
                    job.iter().all(|(key, value)| run.get(key) == Some(value))
                }))
}

/// Refuses a `verb` command whose past run `run_id` would give it `inherited` settings that a job it names sets to another value, in `jobs`, each named job's settings the command line leaves to it; it names each such setting's flag but not the values. Settings only one side gives, and values they agree on, are fine.
pub fn inherited_job_conflict(
    (verb, run_id): (&str, &str),
    inherited: &BTreeMap<String, Json>,
    jobs: &BTreeMap<String, BTreeMap<String, Json>>,
) -> Result<(), String> {
    let actions = &command_parser(verb)?.actions;
    let flag = |name: &String| {
        actions
            .iter()
            .filter(|action| action.dest.as_ref() == Some(name))
            .flat_map(|action| action.option_strings.iter())
            .find(|option| option.starts_with("--") && !option.starts_with("--no-"))
            .cloned()
            .unwrap_or_else(|| name.clone())
    };
    let conflicting: Vec<String> = inherited
        .iter()
        .filter(|(name, value)| {
            jobs.values().any(|settings| {
                settings
                    .get(*name)
                    .is_some_and(|job| !agrees(name, job, value))
            })
        })
        .map(|(name, _)| flag(name))
        .collect();
    if conflicting.is_empty() {
        return Ok(());
    }
    Err(format!(
        "this command names a job and selects from run {run_id}, which set {} differently from the job, so it can't start from both; give {} yourself to choose, or pass --no-inherit to use only the job's settings and this command's flags",
        conflicting.join(", "),
        if conflicting.len() == 1 { "it" } else { "them" }
    ))
}
