//! `runs show` reads one run, its related runs, nodes and root failures, and its failed nodes' errors where the reader may see them.

use crate::person_login::models::LoginHost;
use crate::person_login::types::RunViews;
use dagnet_server::runs::types::FamilyMember;
use std::io::Error;
use std::path::Path;

use uuid::Uuid;

use crate::person_login::_helpers::reads::run_reads::node_errors;
use crate::person_login::_helpers::reads::with_run_reader::with_run_reader;
use crate::person_login::models::RunDetails;

/// One run with its related runs, nodes, root failures, and failed nodes' errors where the reader may see them.
pub(crate) fn show_run<V: RunViews>(
    host: (LoginHost, dagnet_api::api::models::ClientRelease),
    (server, key): ((&str, Option<&Path>), Option<&str>),
    (scope, run_id): ((Uuid, &str), Uuid),
) -> Result<crate::person_login::types::DetailsFor<V>, Error> {
    with_run_reader(host, server, key, async |reader| {
        let id = run_id.to_string();
        let id = id.as_str();
        let family: dagnet_server::runs::models::FamilyPage<V::Run> = reader
            .get((scope, &["runs", id, "family"]), &[], "Reading the run")
            .await?;
        let (mut run, related): (Vec<V::Run>, Vec<V::Run>) = family
            .runs
            .into_iter()
            .partition(|run| run.run_id() == run_id);
        let run = run.pop().ok_or_else(|| {
            Error::other("the server has no such run in this location and target")
        })?;
        let nodes: Vec<V::Node> = reader
            .get(
                (scope, &["runs", id, "nodes"]),
                &[],
                "Reading the run's nodes",
            )
            .await?;
        let root_failures: Vec<V::Root> = reader
            .get(
                (scope, &["runs", id, "root-failures"]),
                &[],
                "Reading the run's root failures",
            )
            .await?;
        let (errors, errors_withheld) = node_errors::<V>(reader, (scope, id), &nodes).await?;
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
