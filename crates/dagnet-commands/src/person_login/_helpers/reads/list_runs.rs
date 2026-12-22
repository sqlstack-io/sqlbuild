//! `runs` lists a location target's runs from the control server, newest first, filtered on the reader's side.

use crate::person_login::models::LoginHost;
use crate::person_login::types::RunViews;
use dagnet_server::runs::types::FamilyMember;
use std::io::Error;
use std::path::Path;

use chrono::{DateTime, SecondsFormat, Utc};
use uuid::Uuid;

use crate::person_login::_helpers::reads::with_run_reader::with_run_reader;
use crate::person_login::constants::{RUN_PAGE_SIZE, RUN_PAGES};
use crate::person_login::models::RunsFilter;

/// The newest runs of the location target that `filter` keeps, reading further pages while it filters.
pub(crate) fn list_runs<V: RunViews>(
    host: (LoginHost, dagnet_api::api::models::ClientRelease),
    (server, key): ((&str, Option<&Path>), Option<&str>),
    scope: (Uuid, &str),
    filter: &RunsFilter,
) -> Result<Vec<V::Run>, Error> {
    let filtered = filter.status.is_some() || filter.job.is_some();
    let page_size = if filtered {
        RUN_PAGE_SIZE
    } else {
        filter.limit
    };
    with_run_reader(host, server, key, async |reader| {
        let mut kept: Vec<V::Run> = Vec::new();
        let mut before: Option<(DateTime<Utc>, Uuid)> = None;
        for _ in 0..RUN_PAGES {
            let mut query = vec![("limit", page_size.to_string())];
            if let Some((queued_at, run_id)) = before {
                query.push((
                    "before_queued_at",
                    queued_at.to_rfc3339_opts(SecondsFormat::AutoSi, true),
                ));
                query.push(("before_run_id", run_id.to_string()));
            }
            let page: crate::person_login::models::RunListing<V::Run> = reader
                .get((scope, &["runs"]), &query, "Reading runs")
                .await?;
            let full = page.runs.len() + page.unreadable.len() >= page_size;
            before = page
                .runs
                .last()
                .map(|run| (V::queued_at(run), run.run_id()))
                .into_iter()
                .chain(
                    page.unreadable
                        .last()
                        .map(|row| (row.queued_at, row.run_id)),
                )
                .min();
            kept.extend(page.runs.into_iter().filter(|run| {
                filter.status.is_none_or(|status| run.status() == status)
                    && filter
                        .job
                        .as_deref()
                        .is_none_or(|job| V::job(run) == Some(job))
            }));
            if !filtered || kept.len() >= filter.limit || !full || before.is_none() {
                break;
            }
        }
        kept.truncate(filter.limit);
        Ok(kept)
    })
}
