//! Read the past runs a command's selectors name, from the server it names or the local Recall history.

use std::collections::{BTreeMap, BTreeSet};

use sqlbuild_orchestration::runs::models::PastRunResults;
use sqlbuild_recall::store::main::open_sqlite_store::open_sqlite_store;
use sqlbuild_recall::store::main::read_run_results::read_run_results;
use sqlbuild_recall::store::main::resolve_run::resolve_run;
use sqlbuild_recall::store::models::{OpenMode, RecallRunResults};

use crate::run_selectors::_helpers::server_runs::server_runs;
use crate::run_selectors::models::PastRunSource;

/// Each run `ids` names, by the ID as typed: a server's run through `from_server`, a local run through `from_recall` with the ID as typed, the full ID and its results; or why one can't be read.
pub(crate) fn past_runs<T>(
    source: &PastRunSource,
    ids: &BTreeSet<String>,
    from_server: impl Fn(PastRunResults) -> T,
    from_recall: impl Fn(&str, String, RecallRunResults) -> Result<T, String>,
) -> Result<BTreeMap<String, T>, String> {
    match source {
        PastRunSource::Server {
            origin,
            ca,
            allow_http_login,
            location_id,
            target,
        } => Ok(server_runs(
            (origin, ca.as_deref(), *allow_http_login),
            (*location_id, target),
            ids,
        )?
        .into_iter()
        .map(|(id, run)| (id, from_server(run)))
        .collect()),
        PastRunSource::Recall { store } => {
            let store = open_sqlite_store(store, OpenMode::ReadOnly).map_err(|error| {
                format!(
                    "can't read the local Recall history for run selectors: {}",
                    error.message
                )
            })?;
            let mut runs: BTreeMap<String, T> = BTreeMap::new();
            for id in ids {
                let run_id = resolve_run(&store, id).map_err(|error| error.message)?;
                let results = read_run_results(&store, &run_id).map_err(|error| error.message)?;
                runs.insert(id.clone(), from_recall(id, run_id, results)?);
            }
            Ok(runs)
        }
        PastRunSource::Unavailable(reason) => Err(reason.clone()),
    }
}
