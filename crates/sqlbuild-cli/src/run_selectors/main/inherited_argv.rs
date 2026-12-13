//! A local command that selects from a past run starts from that run's recorded settings, as a server run does.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use sqlbuild_analysis::graph::main::run_selector_ids::run_selector_ids;
use sqlbuild_recall::store::main::open_sqlite_store::open_sqlite_store;
use sqlbuild_recall::store::main::read_run_settings::read_run_settings;
use sqlbuild_recall::store::main::resolve_run::resolve_run;
use sqlbuild_recall::store::models::OpenMode;

use crate::adhoc::_helpers::planner::{parse, texts};
use crate::adhoc::constants::{COMMAND_DEST, INHERIT_DEST};
use crate::argv::models::Value;
use crate::person_login::main::read_past_runs::read_past_runs;
use crate::run_selectors::main::inherited_command::inherited_command;
use crate::run_selectors::main::selected_past_run::selected_past_run;
use crate::run_selectors::models::{PastRunSettings, PastRunSource};

/// `argv` with the settings of the past run its selectors select from, read from `source`, under its own flags; `None` when it selects from no past run, passes `--no-inherit` or does not parse. `source` is asked only when it selects from one.
pub fn inherited_argv(
    argv: &[String],
    source: impl FnOnce() -> PastRunSource,
) -> Result<Option<Vec<String>>, String> {
    let Ok(parsed) = parse(argv) else {
        return Ok(None);
    };
    let Value::Str(verb) = parsed.value(COMMAND_DEST) else {
        return Ok(None);
    };
    if parsed.value(INHERIT_DEST) != Value::Bool(true) || argv.first() != Some(&verb) {
        return Ok(None);
    }
    let mut select: Vec<String> = texts(&parsed.value("select"));
    select.extend(texts(&parsed.value("positional_select")));
    let ids: BTreeSet<String> = run_selector_ids(&select);
    if ids.is_empty() {
        return Ok(None);
    }
    let recorded = read_settings(&source(), &ids)?;
    match selected_past_run(&ids, &recorded)? {
        Some(run) => inherited_command(argv, run).map(Some),
        None => Ok(None),
    }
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
        } => {
            let ids: Vec<String> = ids.iter().cloned().collect();
            let read = read_past_runs((origin, ca.as_deref()), (*location_id, target), &ids)
                .map_err(|error| error.to_string())?;
            if let Some(error) = read.error {
                return Err(error);
            }
            Ok(read
                .runs
                .iter()
                .map(|(id, run)| (id.clone(), PastRunSettings::from(run)))
                .collect())
        }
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
                let text = read_run_settings(&store, &run_id)
                    .map_err(|error| error.message)?
                    .ok_or_else(|| {
                        format!(
                            "run {id} has no recorded settings, so this command can't start from them: it ran before sqb recorded run settings, or with recall.record_settings = false; pass --no-inherit to select its nodes with only this command's settings"
                        )
                    })?;
                let settings: BTreeMap<String, Json> = serde_json::from_str(&text)
                    .map_err(|error| format!("run {id}'s recorded settings: {error}"))?;
                runs.insert(
                    id.clone(),
                    PastRunSettings {
                        run_id,
                        settings,
                        window: None,
                    },
                );
            }
            Ok(runs)
        }
        PastRunSource::Unavailable(reason) => Err(reason.clone()),
    }
}
