//! `logs` reads a run's last output lines from the control server, and with `--follow` each new line until the run ends.

use crate::person_login::models::LoginHost;
use crate::person_login::types::RunViews;
use dagnet_server::runs::types::FamilyMember;
use std::io::Error;
use std::path::Path;
use std::time::Duration;

use dagnet_server::run_output::models::{OutputPage, OutputRow};
use uuid::Uuid;

use crate::person_login::_helpers::reads::with_run_reader::with_run_reader;
use crate::person_login::constants::{FOLLOW_POLL_MILLIS, OUTPUT_PAGE_ROWS};
use crate::person_login::models::LogsRequest;

/// The run's last output lines as `request` asks, each handed to `emit`, then, when following, each new line until the run ends and its output is read.
pub(crate) fn read_logs<V: RunViews>(
    host: (LoginHost, dagnet_api::api::models::ClientRelease),
    (server, key): ((&str, Option<&Path>), Option<&str>),
    (scope, request): ((Uuid, &str), &LogsRequest),
    mut emit: impl FnMut(&OutputRow) -> Result<(), Error>,
) -> Result<(), Error> {
    with_run_reader(host, server, key, async |reader| {
        let id = request.run_id.to_string();
        let id = id.as_str();
        let lines = ["runs", id, "output", "lines"];
        let mut filters: Vec<(&str, String)> = Vec::new();
        if let Some(node) = &request.node {
            filters.push(("node", node.clone()));
        }
        if let Some(stream) = request.stream {
            filters.push(("stream", stream.as_str().to_owned()));
        }
        let mut query = filters.clone();
        query.push(("tail", "true".into()));
        query.push(("limit", request.tail.clamp(1, OUTPUT_PAGE_ROWS).to_string()));
        let page: OutputPage = reader
            .get((scope, &lines), &query, "Reading the run's output")
            .await?;
        let shown = usize::try_from(request.tail).unwrap_or(usize::MAX);
        for row in page.rows.iter().skip(page.rows.len().saturating_sub(shown)) {
            emit(row)?;
        }
        if !request.follow {
            return Ok(());
        }
        let mut from = page.to;
        loop {
            let family: dagnet_server::runs::models::FamilyPage<V::Run> = reader
                .get((scope, &["runs", id, "family"]), &[], "Reading the run")
                .await?;
            let ended = family
                .runs
                .iter()
                .any(|run| run.run_id() == request.run_id && run.status().is_terminal());
            let mut query = filters.clone();
            query.push(("from", from.to_string()));
            query.push(("limit", OUTPUT_PAGE_ROWS.to_string()));
            let page: OutputPage = reader
                .get((scope, &lines), &query, "Reading the run's output")
                .await?;
            for row in &page.rows {
                emit(row)?;
            }
            from = page.to;
            if page.next.is_some() {
                continue;
            }
            if ended {
                break;
            }
            tokio::time::sleep(Duration::from_millis(FOLLOW_POLL_MILLIS)).await;
        }
        Ok(())
    })
}
