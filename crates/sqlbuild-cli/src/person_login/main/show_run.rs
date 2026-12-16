//! `sqb runs show` reads one run, its related runs, nodes and root failures, and its failed nodes' errors where the reader may see them.

use std::io::Error;
use std::path::Path;

use sqlbuild_orchestration::group_outcomes::models::JobGroupRootFailure;
use sqlbuild_orchestration::runs::models::{RunFamily, RunNodeRecord, RunRecord};
use uuid::Uuid;

use crate::person_login::_helpers::run_reads::{node_errors, with_run_reader};
use crate::person_login::models::RunDetails;

/// One run with its related runs, nodes, root failures, and failed nodes' errors where the reader may see them.
pub(crate) fn show_run(
    server: (&str, Option<&Path>),
    key: Option<&str>,
    (scope, run_id): ((Uuid, &str), Uuid),
) -> Result<RunDetails, Error> {
    with_run_reader(server, key, async |reader| {
        let id = run_id.to_string();
        let id = id.as_str();
        let family: RunFamily = reader
            .get((scope, &["runs", id, "family"]), &[], "Reading the run")
            .await?;
        let (mut run, related): (Vec<RunRecord>, Vec<RunRecord>) = family
            .runs
            .into_iter()
            .partition(|run| run.run_id == run_id);
        let run = run.pop().ok_or_else(|| {
            Error::other("the server has no such run in this location and target")
        })?;
        let nodes: Vec<RunNodeRecord> = reader
            .get(
                (scope, &["runs", id, "nodes"]),
                &[],
                "Reading the run's nodes",
            )
            .await?;
        let root_failures: Vec<JobGroupRootFailure> = reader
            .get(
                (scope, &["runs", id, "root-failures"]),
                &[],
                "Reading the run's root failures",
            )
            .await?;
        let (errors, errors_withheld) = node_errors(reader, (scope, id), &nodes).await?;
        Ok(RunDetails {
            run,
            related,
            nodes,
            root_failures,
            errors,
            errors_withheld,
        })
    })
}
