//! Copy the Recall of a target's finished server runs from the server into the target's own store, which alone records what has arrived.

use std::path::Path;
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};
use dagnet_server::recall_delivery::constants::RECALL_DELIVERY_PASS_SECONDS;
use dagnet_server::recall_delivery::main::deliver_recall::deliver_recall;
use dagnet_server::recall_delivery::models::RecallDeliveryReport;
use pyo3::Python;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StorePurpose};

use crate::recall::_helpers::delivery::connect_delivery;
use crate::recall::models::{DeliveryHost, DeliveryServer};

/// One pass, which DagNet runs over this server and the target's store: list what the server holds within the store's retention in its rolling windows a page at a time, oldest run first, and for each page ask the store which invocations it holds whole, then copy the rest. `None` when the target records no Recall. Copying stops after a time budget and the next pass continues. Settings that do not resolve, or a server that cannot be reached, end the pass with the reason.
pub fn deliver_server_recall(
    py: Python<'_>,
    (project_dir, target): (&Path, &str),
    server: &DeliveryServer<'_>,
    sqlbuild_version: &str,
) -> Option<RecallDeliveryReport> {
    let settings = match resolve_recall_settings(&SettingsRequest {
        project_dir: project_dir.to_path_buf(),
        selected_target: Some(target.to_owned()),
        purpose: StorePurpose::Record,
    }) {
        Ok(settings) if !settings.enabled => return None,
        resolved => resolved.map_err(|error| error.message),
    };
    let since: DateTime<Utc> = settings.as_ref().map_or_else(
        |_| Utc::now(),
        |settings| Utc::now() - TimeDelta::days(i64::from(settings.retention_days)),
    );
    let host = DeliveryHost {
        py,
        ready: settings.and_then(|settings| {
            connect_delivery(server, target).map(|connection| (connection, settings))
        }),
        project_dir,
        sqlbuild_version,
    };
    let deadline: Instant = Instant::now() + Duration::from_secs(RECALL_DELIVERY_PASS_SECONDS);
    Some(deliver_recall(&host, since, deadline))
}
