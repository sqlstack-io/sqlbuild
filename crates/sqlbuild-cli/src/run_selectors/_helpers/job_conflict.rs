//! How a named job's settings compare with those a past run gives a command.

use std::collections::BTreeMap;

use serde_json::Value as Json;
use sqlbuild_cursor::algebra::main::normalize_timestamp_text::normalize_timestamp_text;
use sqlbuild_model_config::model_validation::main::parse_iso_timestamp::parse_iso_timestamp;
use sqlbuild_orchestration::runs::constants::WINDOW_CURSOR_SETTINGS;

use crate::adhoc::constants::{CURSOR_ISO_PYTHON_MINOR, VARS_DEST};

/// Whether a job's `name` = `job` still holds once a command starts from `run`: the same value, or, for `--vars`, which merge key by key, every var the job sets at the same value.
pub(crate) fn agrees(name: &str, job: &Json, run: &Json) -> bool {
    job == run
        || (name == VARS_DEST
            && job
                .as_object()
                .zip(run.as_object())
                .is_some_and(|(job, run)| {
                    job.iter().all(|(key, value)| run.get(key) == Some(value))
                }))
}

/// Whether `name` is one of the cursor window settings.
pub(crate) fn is_cursor(name: &str) -> bool {
    WINDOW_CURSOR_SETTINGS.contains(&name)
}

/// Whether a job's `settings` leave the run's cursor window `inherited` in place: the run has none, or each cursor setting the job gives is the run's bound, a timestamp naming the same instant however it is spelled, whichever cursor flags either uses.
pub(crate) fn keeps_window(
    settings: &BTreeMap<String, Json>,
    inherited: &BTreeMap<String, Json>,
) -> bool {
    !inherited.keys().any(|name| is_cursor(name))
        || settings
            .iter()
            .filter(|(name, _)| is_cursor(name))
            .all(|(name, job)| inherited.get(name).is_some_and(|run| same_bound(job, run)))
}

/// The instant a timestamp cursor bound names and whether it has a zone, as the cursor parser reads it.
fn timestamp(bound: &Json) -> Option<(i64, bool)> {
    parse_iso_timestamp(
        &normalize_timestamp_text(bound.as_str()?),
        CURSOR_ISO_PYTHON_MINOR,
    )
}

/// Whether two cursor bounds are the same: the same text, or timestamps naming the same instant, both with a zone or both without.
fn same_bound(job: &Json, run: &Json) -> bool {
    job == run || timestamp(job).is_some_and(|parsed| timestamp(run) == Some(parsed))
}
