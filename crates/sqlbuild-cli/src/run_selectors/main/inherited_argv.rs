//! A local command that selects from a past run starts from that run's recorded settings, as a server run does.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use sqlbuild_analysis::graph::main::run_selector_ids::run_selector_ids;
use sqlbuild_recall::store::main::open_sqlite_store::open_sqlite_store;
use sqlbuild_recall::store::main::read_run_results::read_run_results;
use sqlbuild_recall::store::main::resolve_run::resolve_run;
use sqlbuild_recall::store::models::OpenMode;

use crate::adhoc::main::inheriting_selectors::inheriting_selectors;
use crate::run_selectors::_helpers::server_runs::server_runs;
use crate::run_selectors::main::inherited_command::inherited_command;
use crate::run_selectors::main::selected_past_run::selected_past_run;
use crate::run_selectors::models::{InheritedCommand, PastRunSettings, PastRunSource};

/// `argv` with the settings of the past run its selectors select from, read from `source`, under its own flags, and where each of its settings came from; `None` when it selects from no past run or passes `--no-inherit`, or when sqb's stricter grammar can't read it and it names no run. `source` is asked only when it selects from one.
pub fn inherited_argv(
    argv: &[String],
    source: impl FnOnce() -> PastRunSource,
) -> Result<Option<InheritedCommand>, String> {
    let selectors: Vec<String> = match inheriting_selectors(argv) {
        Ok(selectors) => selectors,
        Err(_) if run_selector_ids(&attached_values(argv)).is_empty() => return Ok(None),
        Err(error) => return Err(error),
    };
    let ids: BTreeSet<String> = run_selector_ids(&selectors);
    if ids.is_empty() {
        return Ok(None);
    }
    let recorded = read_settings(&source(), &ids)?;
    match selected_past_run(&ids, &recorded)? {
        Some(run) => inherited_command(argv, run).map(Some),
        None => Ok(None),
    }
}

/// Each of `argv`'s strings with any option name written onto its value, as in `--select=failed:X` or `-sfailed:X`, left off, so a raw scan sees the value.
fn attached_values(argv: &[String]) -> Vec<String> {
    let mut values: Vec<String> = Vec::new();
    for token in argv {
        let value: &str = match token.strip_prefix("--") {
            Some(long) => long
                .split_once('=')
                .map_or(token.as_str(), |(_, value)| value),
            None => token
                .strip_prefix("-s")
                .filter(|value| !value.is_empty())
                .unwrap_or(token),
        };
        values.push(value.to_owned());
    }
    values
}

/// The settings each of the runs `ids` name recorded; a run that recorded none is refused, as the command can't start from them.
fn read_settings(
    source: &PastRunSource,
    ids: &BTreeSet<String>,
) -> Result<BTreeMap<String, PastRunSettings>, String> {
    match source {
        PastRunSource::Server {
            origin,
            ca,
            location_id,
            target,
        } => Ok(
            server_runs((origin, ca.as_deref()), (*location_id, target), ids)?
                .iter()
                .map(|(id, run)| (id.clone(), PastRunSettings::from(run)))
                .collect(),
        ),
        PastRunSource::Recall { store } => {
            let store = open_sqlite_store(store, OpenMode::ReadOnly).map_err(|error| {
                format!(
                    "can't read the local Recall history for run selectors: {}",
                    error.message
                )
            })?;
            let mut runs: BTreeMap<String, PastRunSettings> = BTreeMap::new();
            for id in ids {
                let run_id = resolve_run(&store, id).map_err(|error| error.message)?;
                let text = read_run_results(&store, &run_id)
                    .map_err(|error| error.message)?
                    .settings
                    .ok_or_else(|| {
                        format!(
                            "run {id} has no recorded settings, so this command can't start from them: it ran before sqb recorded run settings, with recall.record_settings = false, or with flags sqb couldn't record; pass --no-inherit to select its nodes with only this command's settings"
                        )
                    })?;
                let settings: BTreeMap<String, Json> = serde_json::from_str(&text)
                    .map_err(|error| format!("run {id}'s recorded settings: {error}"))?;
                runs.insert(id.clone(), PastRunSettings { run_id, settings });
            }
            Ok(runs)
        }
        PastRunSource::Unavailable(reason) => Err(reason.clone()),
    }
}
