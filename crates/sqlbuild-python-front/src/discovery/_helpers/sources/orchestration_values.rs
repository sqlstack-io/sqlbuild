//! Check the values of TOML jobs and groups at compile, with the checks publication applies.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use pyo3::prelude::Python;
use serde_json::Value;
use sqlbuild_analysis::job_settings::main::group_setting_mismatch::group_setting_mismatch;
use sqlbuild_cli::argv::main::job_settings_arguments::job_settings_arguments;
use sqlbuild_discovery::models::{DiscoveryFailure, FailureKind};
use sqlbuild_discovery::orchestration_files::models::{
    DependencySettings, FilePosition, JobGroupDependencies, JobGroupFile, OrchestrationInventory,
    Positioned, RunFile, ScheduleSource, StartBy as DeclaredTime,
};
use sqlbuild_orchestration::declarations::models::{Schedule, StartBy};
use sqlbuild_orchestration::scheduler::main::next_schedule_time::next_schedule_time;
use sqlbuild_orchestration::scheduler::main::parse_cron::parse_cron;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_selector_syntax::selector::main::parse_selector::parse_selector;

use sqlbuild_python_base::orchestration_reads::main::run_resources::run_resources;

/// How many of a cron group's due times `floors_before_deadlines` reads, a week of a daily schedule.
const FLOOR_CHECKED_DUE_TIMES: usize = 7;

/// The job setting that takes over held dynamic models, which `[dynamic]` must allow.
const IGNORE_DYNAMIC_GRACE: &str = "ignore_dynamic_grace";

/// A `D017` at `position` of `path`, worded as discovery words its own.
type ValueError = (FilePosition, String);

/// The first invalid schedule, setting, resource limit, selector, `start_by` or `not_before`, as `D017` at its file, line and column.
pub(crate) fn check_orchestration_values(
    py: Python<'_>,
    (inventory, allow_ignore_grace): (&OrchestrationInventory, bool),
) -> Result<(), DiscoveryFailure> {
    let runs = inventory
        .jobs
        .iter()
        .map(|(path, job)| (path, &job.run))
        .chain(
            inventory
                .groups
                .iter()
                .map(|(path, group)| (path, &group.run)),
        );
    for (path, run) in runs {
        schedule_values(run).map_err(|error| failure(path, error))?;
    }
    for (path, job) in &inventory.jobs {
        for selector in job.select.iter().chain(&job.exclude) {
            selector_syntax(selector).map_err(|error| failure(path, error))?;
        }
        let mut settings: BTreeMap<String, Value> = BTreeMap::new();
        for (key, value) in &job.settings {
            settings.insert(key.clone(), value.clone());
            job_settings_arguments(&BTreeMap::from([(key.clone(), value.clone())]))
                .map_err(|message| failure(path, (job.setting_positions[key], message)))?;
        }
        if !allow_ignore_grace && job.settings.get(IGNORE_DYNAMIC_GRACE) == Some(&Value::Bool(true))
        {
            return Err(failure(
                path,
                (
                    job.setting_positions[IGNORE_DYNAMIC_GRACE],
                    "ignore_dynamic_grace needs [dynamic] allow_ignore_grace = true in \
                     sqlbuild_project.toml"
                        .to_owned(),
                ),
            ));
        }
        if let Some(first) = job.setting_positions.values().min() {
            job_settings_arguments(&settings)
                .map_err(|message| failure(path, (*first, message)))?;
        }
        if let Some(resources) = &job.resources {
            run_resources(&job.run.name.value, &resources.value).map_err(|error| {
                failure(path, (resources.position, error.value(py).to_string()))
            })?;
        }
    }
    for (path, group) in &inventory.groups {
        if let Some(message) = group_setting_mismatch(inventory, group) {
            return Err(failure(path, (group.run.name.position, message)));
        }
        let schedule_zone: Option<&str> = group
            .run
            .schedule
            .as_ref()
            .map(|schedule| schedule.timezone.value.as_str());
        let deadlines = member_deadlines(&group.dependencies, schedule_zone)
            .map_err(|error| failure(path, error))?;
        let floors = member_floors(&group.dependencies, schedule_zone)
            .map_err(|error| failure(path, error))?;
        floors_before_deadlines(group, (&floors, &deadlines))
            .map_err(|error| failure(path, error))?;
    }
    Ok(())
}

/// Refuses a member whose `not_before` comes after its `start_by` in a run the group's cron schedule starts, counted from each of its next due times; other groups' runs start when a sensor or a person asks, and their deadline wins over the floor.
fn floors_before_deadlines(
    group: &JobGroupFile,
    (floors, deadlines): (&BTreeMap<String, StartBy>, &BTreeMap<String, StartBy>),
) -> Result<(), ValueError> {
    let Some(schedule) = &group.run.schedule else {
        return Ok(());
    };
    let ScheduleSource::Cron(cron) = &schedule.source else {
        return Ok(());
    };
    let daily = Schedule::Cron {
        expression: cron.value.clone(),
        timezone: schedule.timezone.value.clone(),
    };
    for (member, floor) in floors {
        let (Some(deadline), Some(settings)) = (
            deadlines.get(member),
            group.dependencies.members.get(member),
        ) else {
            continue;
        };
        let mut due: DateTime<Utc> = DateTime::UNIX_EPOCH;
        for _ in 0..FLOOR_CHECKED_DUE_TIMES {
            let Ok(Some(next)) = next_schedule_time(&daily, due) else {
                break;
            };
            due = next;
            if let (Ok(floor_at), Ok(deadline_at)) =
                (floor.first_after(due), deadline.first_after(due))
                && floor_at > deadline_at
            {
                let position = settings
                    .not_before
                    .as_ref()
                    .map_or(group.run.name.position, |written| written.position);
                return Err((
                    position,
                    format!(
                        "dependencies.{member}.not_before = \"{}\" comes after its start_by = \"{}\" in the run due at {due}; {member} must be able to start between them",
                        floor.time, deadline.time
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn failure(path: &str, (FilePosition { line, column }, message): ValueError) -> DiscoveryFailure {
    DiscoveryFailure {
        kind: FailureKind::Orchestration,
        message: format!("{path}:{line}:{column}: {message}"),
        help: None,
    }
}

fn schedule_values(run: &RunFile) -> Result<(), ValueError> {
    let Some(schedule) = &run.schedule else {
        return Ok(());
    };
    let timezone: &Positioned<String> = &schedule.timezone;
    timezone.value.parse::<Tz>().map_err(|error| {
        (
            timezone.position,
            format!("schedule timezone is not an IANA time zone: {error}"),
        )
    })?;
    if let ScheduleSource::Cron(cron) = &schedule.source {
        parse_cron(&cron.value, &timezone.value).map_err(|error| {
            let reason: String = match error {
                ControlError::Invalid(reason) => reason,
                other => other.to_string(),
            };
            (cron.position, format!("schedule cron: {reason}"))
        })?;
    }
    if let Some(starts_at) = &schedule.starts_at {
        serde_json::from_value::<DateTime<Utc>>(Value::String(starts_at.value.clone())).map_err(
            |error| {
                (
                    starts_at.position,
                    format!("schedule starts_at must be an RFC 3339 timestamp: {error}"),
                )
            },
        )?;
    }
    Ok(())
}

fn selector_syntax(selector: &Positioned<String>) -> Result<(), ValueError> {
    let parts = selector
        .value
        .split_whitespace()
        .flat_map(|token| token.split(','));
    for part in parts {
        parse_selector(part).map_err(|error| (selector.position, error.message))?;
    }
    Ok(())
}

/// Each member's `start_by`, read in the zone written with it, else in `schedule_zone`; refused where it is written when it has neither or names no IANA zone.
pub(crate) fn member_deadlines(
    dependencies: &JobGroupDependencies,
    schedule_zone: Option<&str>,
) -> Result<BTreeMap<String, StartBy>, ValueError> {
    member_times(
        dependencies,
        schedule_zone,
        ("start_by", |settings| settings.start_by.as_ref()),
    )
}

/// Each member's `not_before`, read as `member_deadlines` reads `start_by`.
pub(crate) fn member_floors(
    dependencies: &JobGroupDependencies,
    schedule_zone: Option<&str>,
) -> Result<BTreeMap<String, StartBy>, ValueError> {
    member_times(
        dependencies,
        schedule_zone,
        ("not_before", |settings| settings.not_before.as_ref()),
    )
}

/// Each member's time of day `key`, picked from its settings by `pick`, with the zone it is read in.
fn member_times(
    dependencies: &JobGroupDependencies,
    schedule_zone: Option<&str>,
    (key, pick): (
        &str,
        fn(&DependencySettings) -> Option<&Positioned<DeclaredTime>>,
    ),
) -> Result<BTreeMap<String, StartBy>, ValueError> {
    let mut deadlines: BTreeMap<String, StartBy> = BTreeMap::new();
    for (member, settings) in &dependencies.members {
        let Some(start_by) = pick(settings) else {
            continue;
        };
        let time = format!("{:02}:{:02}", start_by.value.hour, start_by.value.minute);
        let setting = format!("dependencies.{member}.{key} = \"{time}\"");
        let Some(timezone) = start_by.value.timezone.as_deref().or(schedule_zone) else {
            return Err((
                start_by.position,
                format!(
                    "{setting} has no time zone and the group has no schedule to take one from; write one, such as \"{time} UTC\""
                ),
            ));
        };
        timezone.parse::<Tz>().map_err(|_| {
            (
                start_by.position,
                format!(
                    "{setting}: unknown time zone '{timezone}'; use an IANA name, such as \"Europe/London\""
                ),
            )
        })?;
        deadlines.insert(
            member.clone(),
            StartBy {
                time,
                timezone: timezone.to_owned(),
            },
        );
    }
    Ok(deadlines)
}
