//! A job group's `[dependencies]` table, read with positions for every error.

use std::collections::BTreeSet;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::orchestration_files::_helpers::reading::{error_at, toml_error};
use sqlbuild_model_config::model_validation::main::fixed_duration_seconds::fixed_duration_seconds;

use crate::orchestration_files::constants::{
    DEPENDENCIES_KEY, DEPENDENCY_FAILURE_KEY, DEPENDENCY_FAILURE_VALUES, START_BY_KEY,
    WAIT_FOR_KEY, WAIT_FOR_VALUES,
};
use crate::orchestration_files::errors::FileError;
use crate::orchestration_files::models::{
    DependencyFailure, DependencySettings, JobGroupDependencies, StartBy, WaitFor,
};

/// The group's `[dependencies]`, each override naming one of `members`; defaults when absent. A member's `start_by` needs its `on_failure`, its own or the group's, to be `run`.
pub(crate) fn group_dependencies(
    text: &str,
    members: &BTreeSet<String>,
) -> Result<JobGroupDependencies, FileError> {
    let table = DeTable::parse(text).map_err(|error| toml_error(text, &error))?;
    let Some(written) = table.get_ref().get(DEPENDENCIES_KEY) else {
        return Ok(JobGroupDependencies::default());
    };
    let entries = as_table(text, written, DEPENDENCIES_KEY)?;
    let mut dependencies = JobGroupDependencies::default();
    let mut deadlines: Vec<(&str, usize)> = Vec::new();
    for (key, value) in entries {
        let name: &str = key.get_ref();
        if [WAIT_FOR_KEY, DEPENDENCY_FAILURE_KEY].contains(&name) {
            dependencies.defaults = setting(text, (name, value), dependencies.defaults)?;
            continue;
        }
        if !members.contains(name) {
            return Err(error_at(
                text,
                key.span().start,
                format!(
                    "dependencies.{name} is neither `{WAIT_FOR_KEY}`, `{DEPENDENCY_FAILURE_KEY}` nor a job in `jobs`"
                ),
            ));
        }
        let mut overrides = DependencySettings::default();
        for (key, value) in as_table(text, value, &format!("{DEPENDENCIES_KEY}.{name}"))? {
            let setting_name: &str = key.get_ref();
            if setting_name == START_BY_KEY {
                overrides.start_by = Some(start_by(text, value)?);
                deadlines.push((name, key.span().start));
                continue;
            }
            if ![WAIT_FOR_KEY, DEPENDENCY_FAILURE_KEY].contains(&setting_name) {
                return Err(error_at(
                    text,
                    key.span().start,
                    format!(
                        "unknown dependencies.{name} key '{setting_name}'; expected `{WAIT_FOR_KEY}`, `{DEPENDENCY_FAILURE_KEY}` or `{START_BY_KEY}`"
                    ),
                ));
            }
            overrides = setting(text, (setting_name, value), overrides)?;
        }
        dependencies.members.insert(name.to_owned(), overrides);
    }
    for (member, position) in deadlines {
        let on_failure = dependencies.members[member]
            .on_failure
            .or(dependencies.defaults.on_failure);
        if on_failure != Some(DependencyFailure::Run) {
            return Err(error_at(
                text,
                position,
                format!(
                    "dependencies.{member}.{START_BY_KEY} needs {DEPENDENCY_FAILURE_KEY} = \"run\", as {member} may start before the jobs it depends on end"
                ),
            ));
        }
    }
    Ok(dependencies)
}

/// A member's `start_by`: a duration after the group run starts, such as `"3h"`, or a time of day.
fn start_by(text: &str, value: &Spanned<DeValue<'_>>) -> Result<StartBy, FileError> {
    let written: Option<&str> = value.get_ref().as_str();
    if let Some(time) = written.filter(|written| written.contains(':')) {
        return clock_start_by(text, (time, value.span().start));
    }
    written
        .and_then(fixed_duration_seconds)
        .and_then(|seconds| u64::try_from(seconds).ok())
        .filter(|seconds| *seconds > 0)
        .map(|seconds| StartBy::After { seconds })
        .ok_or_else(|| {
            error_at(
                text,
                value.span().start,
                format!(
                    "{START_BY_KEY} must be a duration after the group run starts, such as \"3h\" or \"90m\""
                ),
            )
        })
}

/// A `start_by` time of day, such as `"00:05"`.
fn clock_start_by(text: &str, (time, position): (&str, usize)) -> Result<StartBy, FileError> {
    Err(error_at(
        text,
        position,
        format!(
            "{START_BY_KEY} = \"{time}\" is not supported yet; a time of day is planned, so use a duration after the group run starts, such as \"3h\", for now"
        ),
    ))
}

fn as_table<'a, 'i>(
    text: &str,
    value: &'a Spanned<DeValue<'i>>,
    what: &str,
) -> Result<&'a DeTable<'i>, FileError> {
    value
        .get_ref()
        .as_table()
        .ok_or_else(|| error_at(text, value.span().start, format!("{what} must be a table")))
}

/// `settings` with one `wait_for` or `on_failure` value set.
fn setting(
    text: &str,
    (name, value): (&str, &Spanned<DeValue<'_>>),
    settings: DependencySettings,
) -> Result<DependencySettings, FileError> {
    let allowed: &[&str] = if name == WAIT_FOR_KEY {
        &WAIT_FOR_VALUES
    } else {
        &DEPENDENCY_FAILURE_VALUES
    };
    let written: Option<&str> = value.get_ref().as_str();
    let Some(chosen) = written.filter(|chosen| allowed.contains(chosen)) else {
        let quoted: Vec<String> = allowed.iter().map(|value| format!("\"{value}\"")).collect();
        return Err(error_at(
            text,
            value.span().start,
            format!("{name} must be one of {}", quoted.join(", ")),
        ));
    };
    let failure = |on_failure: DependencyFailure| DependencySettings {
        on_failure: Some(on_failure),
        ..settings
    };
    match chosen {
        "node" => Err(error_at(
            text,
            value.span().start,
            "wait_for = \"node\" is not supported yet; it is planned, so use \"job\" for now"
                .to_owned(),
        )),
        "job" => Ok(DependencySettings {
            wait_for: Some(WaitFor::Job),
            ..settings
        }),
        "skip" => Ok(failure(DependencyFailure::Skip)),
        "run" => Ok(failure(DependencyFailure::Run)),
        _ => Ok(failure(DependencyFailure::Partial)),
    }
}
