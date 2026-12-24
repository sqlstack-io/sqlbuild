//! Copy the Recall of a target's finished server runs from the server into the target's own store, which alone records what has arrived.

use std::path::Path;

use chrono::{DateTime, TimeDelta, Utc};
use pyo3::Python;
use sqlbuild_orchestration::platform::models::LocationHealth;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StorePurpose};

use crate::recall::_helpers::delivery::{connect_delivery, deliver_listed, delivery_report};
use crate::recall::models::{DeliveryServer, DeliveryTally};

/// One pass: list what the server holds within the store's retention in its rolling windows a page at a time, oldest run first, and for each page ask the store which invocations rows it has, then copy the rest, child rows before each invocations row. `None` when the target records no Recall. Copying stops after a time budget and the next pass continues; counting what the store lacks covers every page the pass read, and one that fails counts only the pages before it, which still name its oldest missing run.
pub fn deliver_server_recall(
    py: Python<'_>,
    (project_dir, target): (&Path, &str),
    server: &DeliveryServer<'_>,
    sqlbuild_version: &str,
) -> Option<LocationHealth> {
    let settings = match resolve_recall_settings(&SettingsRequest {
        project_dir: project_dir.to_path_buf(),
        selected_target: Some(target.to_owned()),
        purpose: StorePurpose::Record,
    }) {
        Ok(settings) if !settings.enabled => return None,
        Ok(settings) => settings,
        Err(error) => {
            return Some(delivery_report(
                DeliveryTally::default(),
                Some(&error.message),
            ));
        }
    };
    let since: DateTime<Utc> = Utc::now() - TimeDelta::days(i64::from(settings.retention_days));
    let (tally, error) = match connect_delivery(server, target) {
        Ok(connection) => deliver_listed(
            py,
            &connection,
            (project_dir, &settings, sqlbuild_version),
            since,
        ),
        Err(error) => (DeliveryTally::default(), Some(error)),
    };
    Some(delivery_report(tally, error.as_deref()))
}
