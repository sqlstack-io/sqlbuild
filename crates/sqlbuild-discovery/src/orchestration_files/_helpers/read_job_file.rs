//! Read one job file.

use std::collections::BTreeMap;

use toml::Spanned;

use crate::orchestration_files::_helpers::raw::{RawClone, RawJanitor, RawJob};
use crate::orchestration_files::constants::{CLONE_TABLE, JANITOR_TABLE};
use crate::orchestration_files::models::{JanitorFile, JobFile, JobWorkFile};
use dagnet_project::orchestration_files::errors::FileError;
use dagnet_project::orchestration_files::main::error_at::error_at;
use dagnet_project::orchestration_files::main::nonblank::nonblank;
use dagnet_project::orchestration_files::main::position::position;
use dagnet_project::orchestration_files::main::positioned::positioned;
use dagnet_project::orchestration_files::main::read_run_file::read_run_file;
use dagnet_project::orchestration_files::main::toml_error::toml_error;
use dagnet_project::orchestration_files::models::{FilePosition, Positioned, RunFile};

/// The job `text` declares, its shared fields read as every project host reads them, or the first problem with it and where it is.
pub(crate) fn read_job_file(text: &str) -> Result<JobFile, FileError> {
    let run: RunFile = read_run_file(text)?;
    let mut raw: RawJob = toml::from_str(text).map_err(|error| toml_error(text, &error))?;
    let work: JobWorkFile = work(text, (raw.clone.take(), raw.janitor.take()))?;
    if let (false, Some((_, value))) = (work == JobWorkFile::Build, raw.settings.iter().next()) {
        return Err(FileError {
            help: Some("remove [settings]; they are `sqb build` flags".to_owned()),
            ..error_at(
                text,
                value.span().start,
                "only a build job takes [settings]".to_owned(),
            )
        });
    }
    if let (JobWorkFile::Janitor(_), Some(retry)) = (&work, &raw.retry) {
        return Err(FileError {
            help: Some("remove [retry]; a failed janitor run is rerun as a whole".to_owned()),
            ..error_at(
                text,
                retry.span().start,
                "a janitor job has no nodes to retry".to_owned(),
            )
        });
    }
    let resources: Option<Positioned<serde_json::Map<String, serde_json::Value>>> = raw
        .container_limits
        .map(|limits| json_table(text, limits))
        .transpose()?;
    let mut settings: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    let mut setting_positions: BTreeMap<String, FilePosition> = BTreeMap::new();
    for (key, value) in raw.settings {
        let value = positioned(text, value);
        settings.insert(
            key.clone(),
            serde_json::to_value(value.value).unwrap_or_default(),
        );
        setting_positions.insert(key, value.position);
    }
    let select: Option<Positioned<String>> = match (&work, raw.select) {
        (JobWorkFile::Janitor(_), select) => {
            if let Some((key, start)) = select
                .map(|select| ("select", select.span().start))
                .or_else(|| {
                    raw.exclude
                        .as_ref()
                        .map(|exclude| ("exclude", exclude.span().start))
                })
            {
                return Err(FileError {
                    help: Some(format!(
                        "remove `{key}`; a [{JANITOR_TABLE}] job has no selection"
                    )),
                    ..error_at(
                        text,
                        start,
                        "a janitor job cleans up its whole target".to_owned(),
                    )
                });
            }
            None
        }
        (_, Some(select)) => Some(nonblank(text, select, "select")?),
        (_, None) => return Err(error_at(text, 0, "missing field `select`".to_owned())),
    };
    Ok(JobFile {
        run,
        work,
        select,
        exclude: raw
            .exclude
            .filter(|exclude| !exclude.get_ref().trim().is_empty())
            .map(|exclude| positioned(text, exclude)),
        resources,
        settings,
        setting_positions,
    })
}

/// The job's kind: `[clone]`, `[janitor]`, or neither for a build; never both.
fn work(
    text: &str,
    tables: (Option<Spanned<RawClone>>, Option<Spanned<RawJanitor>>),
) -> Result<JobWorkFile, FileError> {
    match tables {
        (None, None) => Ok(JobWorkFile::Build),
        (Some(clone), None) => {
            let RawClone {
                from,
                hard_copy,
                concurrency,
            } = clone.into_inner();
            Ok(JobWorkFile::Clone {
                from: nonblank(text, from, "clone.from")?,
                hard_copy,
                concurrency: count(text, (CLONE_TABLE, "concurrency"), 1, concurrency)?,
            })
        }
        (None, Some(janitor)) => {
            let RawJanitor {
                retention_days,
                direct_state_history_versions,
                keep_in_use,
            } = janitor.into_inner();
            if let Some(keep) = keep_in_use.as_ref().filter(|keep| !*keep.get_ref()) {
                return Err(FileError {
                    help: Some("omit it to use the project's setting".to_owned()),
                    ..error_at(
                        text,
                        keep.span().start,
                        format!("{JANITOR_TABLE}.keep_in_use can only be true"),
                    )
                });
            }
            Ok(JobWorkFile::Janitor(JanitorFile {
                retention_days: count(text, (JANITOR_TABLE, "retention_days"), 0, retention_days)?,
                direct_state_history_versions: count(
                    text,
                    (JANITOR_TABLE, "direct_state_history_versions"),
                    0,
                    direct_state_history_versions,
                )?,
                keep_in_use: keep_in_use.map(Spanned::into_inner),
            }))
        }
        (Some(_), Some(janitor)) => Err(error_at(
            text,
            janitor.span().start,
            format!("a job is a build, a [{CLONE_TABLE}] or a [{JANITOR_TABLE}] job, not both"),
        )),
    }
}

/// A whole-number `[table]` setting, which must be `minimum` or more.
fn count(
    text: &str,
    (table, key): (&str, &str),
    minimum: u32,
    value: Option<Spanned<i64>>,
) -> Result<Option<u32>, FileError> {
    let Some(value) = value else {
        return Ok(None);
    };
    match u32::try_from(*value.get_ref()) {
        Ok(number) if number >= minimum => Ok(Some(number)),
        Ok(_) | Err(_) => Err(error_at(
            text,
            value.span().start,
            format!("{table}.{key} must be a whole number of {minimum} or more"),
        )),
    }
}

/// A TOML table as JSON, positioned where it is written.
fn json_table(
    text: &str,
    table: Spanned<toml::Table>,
) -> Result<Positioned<serde_json::Map<String, serde_json::Value>>, FileError> {
    let start: usize = table.span().start;
    match serde_json::to_value(table.into_inner()) {
        Ok(serde_json::Value::Object(value)) => Ok(Positioned {
            value,
            position: position(text, start),
        }),
        Ok(_) | Err(_) => Err(error_at(
            text,
            start,
            "container_limits must be a table of plain values".to_owned(),
        )),
    }
}
