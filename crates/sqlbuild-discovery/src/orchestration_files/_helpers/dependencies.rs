//! A job group's `[dependencies]` table, read with positions for every error.

use std::collections::BTreeSet;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::orchestration_files::_helpers::reading::{error_at, position, toml_error};

use crate::orchestration_files::constants::{
    DEPENDENCIES_KEY, DEPENDENCY_FAILURE_KEY, DEPENDENCY_FAILURE_VALUES, HOURS_IN_A_DAY,
    MINUTES_IN_AN_HOUR, START_BY_KEY, WAIT_FOR_KEY, WAIT_FOR_VALUES,
};
use crate::orchestration_files::errors::FileError;
use crate::orchestration_files::models::{
    DependencyFailure, DependencySettings, JobGroupDependencies, Positioned, StartBy, WaitFor,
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
                overrides.start_by = Some(Positioned {
                    value: start_by(text, value)?,
                    position: position(text, value.span().start),
                });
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

/// A member's `start_by`: a time of day, such as `"06:00"`, optionally followed by a zone, such as `"06:00 Europe/London"`.
fn start_by(text: &str, value: &Spanned<DeValue<'_>>) -> Result<StartBy, FileError> {
    let written: Option<&str> = value.get_ref().as_str();
    written.and_then(clock_time).ok_or_else(|| {
        error_at(
            text,
            value.span().start,
            format!(
                "{START_BY_KEY} must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported"
            ),
        )
    })
}

/// `"HH:MM"` or `"HH:MM <zone>"`, the hour 0 to 23 and the minute two digits from 00 to 59.
fn clock_time(written: &str) -> Option<StartBy> {
    let (time, timezone) = match written.split_once(' ') {
        Some((time, zone)) if !zone.trim().is_empty() => (time, Some(zone.trim().to_owned())),
        Some(_) => return None,
        None => (written, None),
    };
    let (hour, minute) = time.split_once(':')?;
    let digits = |part: &str, widths: std::ops::RangeInclusive<usize>| {
        (widths.contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())).then(
            || {
                part.bytes()
                    .fold(0_u8, |number, byte| number * 10 + (byte - b'0'))
            },
        )
    };
    let (hour, minute) = (digits(hour, 1..=2)?, digits(minute, 2..=2)?);
    (hour < HOURS_IN_A_DAY && minute < MINUTES_IN_AN_HOUR).then_some(StartBy {
        hour,
        minute,
        timezone,
    })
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
    mut settings: DependencySettings,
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
    match chosen {
        "node" => {
            return Err(error_at(
                text,
                value.span().start,
                "wait_for = \"node\" is not supported yet; it is planned, so use \"job\" for now"
                    .to_owned(),
            ));
        }
        "job" => settings.wait_for = Some(WaitFor::Job),
        "skip" => settings.on_failure = Some(DependencyFailure::Skip),
        "run" => settings.on_failure = Some(DependencyFailure::Run),
        _ => settings.on_failure = Some(DependencyFailure::Partial),
    }
    Ok(settings)
}
