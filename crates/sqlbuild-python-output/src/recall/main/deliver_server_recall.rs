//! Copy the Recall of a target's finished server runs from the server into the target's own store, which alone records what has arrived.

use std::path::Path;
use std::time::SystemTime;

use chrono::{DateTime, TimeDelta, Utc};
use pyo3::Python;
use sqlbuild_orchestration::platform::models::LocationHealth;
use sqlbuild_recall::records::main::format_timestamp::format_timestamp;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{RecallSettings, SettingsRequest, StorePurpose};

use crate::recall::_helpers::delivery::{
    close_delivery_store, connect_delivery, copy_missing, open_delivery_store, stopped,
};
use crate::recall::models::DeliveryServer;

/// One pass: list what the server holds within the store's retention, ask the store which invocations rows it has, then copy the rest, oldest run first, child rows before each invocations row. `None` when the target records no Recall. A pass stops after a time budget; the next continues.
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
        Err(error) => return Some(stopped(((0, None), (0, 0)), &error.message)),
    };
    let since: DateTime<Utc> = Utc::now() - TimeDelta::days(i64::from(settings.retention_days));
    Some(
        delivery_pass(
            py,
            (project_dir, target),
            server,
            (&settings, since, sqlbuild_version),
        )
        .unwrap_or_else(|health| *health),
    )
}

/// Connect and list, open the store, copy, then close the store; a step that fails ends the pass with its report, and a listing with nothing in it is a clean pass.
fn delivery_pass(
    py: Python<'_>,
    (project_dir, target): (&Path, &str),
    server: &DeliveryServer<'_>,
    (settings, since, sqlbuild_version): (&RecallSettings, DateTime<Utc>, &str),
) -> Result<LocationHealth, Box<LocationHealth>> {
    let (connection, listed) = connect_delivery(py, server, target, since)?;
    if listed.is_empty() {
        return Ok(LocationHealth::RecallDelivery {
            missing: 0,
            oldest_missing_at: None,
            delivered: 0,
            incomplete: 0,
            error: None,
        });
    }
    let store = open_delivery_store(project_dir, settings, &listed, sqlbuild_version)?;
    let outcome = copy_missing(
        py,
        &connection,
        &store,
        (&listed, &format_timestamp(SystemTime::from(since))),
    );
    close_delivery_store(store);
    Ok(outcome)
}
