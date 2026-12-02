//! The warehouses a run connects with, derived from its frozen request and its snapshot's published connection.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::runs::models::{RunKind, RunRequest};
use crate::snapshots::constants::{
    BUILD_WAREHOUSE_GROUP, CONNECTION_DOCUMENT, JOB_WAREHOUSE_SETTING,
};
use crate::snapshots::main::reads::read_snapshots_documents::read_snapshots_documents;
use crate::snapshots::models::{ConnectionDetails, EffectiveWarehouse, WarehouseOrigin};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

fn own(warehouse: &str, (job, origin): (Option<&str>, WarehouseOrigin)) -> EffectiveWarehouse {
    EffectiveWarehouse {
        group: BUILD_WAREHOUSE_GROUP.to_owned(),
        job: job.map(String::from),
        warehouse: Some(warehouse.to_owned()),
        origin,
        setting: Some(match origin {
            WarehouseOrigin::Request => "--warehouse".to_owned(),
            _ => format!("[settings] {JOB_WAREHOUSE_SETTING}"),
        }),
        environment: Vec::new(),
    }
}

fn setting(settings: &std::collections::BTreeMap<String, serde_json::Value>) -> Option<&str> {
    settings.get(JOB_WAREHOUSE_SETTING)?.as_str()
}

/// What a job, group member or ad-hoc request runs on: a `--warehouse` or a job's own warehouse
/// holds the whole run, as do named jobs that all set one warehouse; otherwise each named job's
/// nodes run on its own and the rest on the target's `build` warehouse, as the connection its
/// own snapshot published sets it. Group runs pass each member's request, as members may run on
/// different versions; the result names each warehouse once per job.
pub(crate) fn run_warehouses(
    requests: &[(&RunRequest, Option<&ConnectionDetails>)],
) -> Vec<EffectiveWarehouse> {
    let mut used: Vec<EffectiveWarehouse> = Vec::new();
    for (request, connection) in requests {
        let build: Option<&EffectiveWarehouse> = connection.and_then(|details| {
            details.warehouses.iter().find(|warehouse| {
                warehouse.group == BUILD_WAREHOUSE_GROUP && warehouse.job.is_none()
            })
        });
        let mut rows: Vec<EffectiveWarehouse> = Vec::new();
        if let Some(warehouse) = setting(&request.settings) {
            rows.push(match request.kind {
                RunKind::Adhoc => own(warehouse, (None, WarehouseOrigin::Request)),
                _ => own(
                    warehouse,
                    (request.job_key.as_deref(), WarehouseOrigin::Job),
                ),
            });
        } else {
            rows.extend(request.jobs.iter().filter_map(|(job, pinned)| {
                setting(&pinned.settings)
                    .map(|warehouse| own(warehouse, (Some(job), WarehouseOrigin::Job)))
            }));
            let one: bool = rows.len() == request.jobs.len()
                && !rows.is_empty()
                && rows.iter().all(|row| row.warehouse == rows[0].warehouse);
            if !one {
                rows.extend(build.cloned());
            }
        }
        for row in rows {
            if !used.contains(&row) {
                used.push(row);
            }
        }
    }
    used
}

/// [`run_warehouses`] for `requests`, each read with the connection its own snapshot published.
pub(crate) async fn requests_warehouses(
    transaction: ControlTransaction,
    requests: &[RunRequest],
) -> Result<(ControlTransaction, Vec<EffectiveWarehouse>), ControlError> {
    let snapshots: BTreeSet<Uuid> = requests.iter().map(|request| request.snapshot_id).collect();
    let (transaction, documents) =
        read_snapshots_documents(transaction, &snapshots, Some(&[CONNECTION_DOCUMENT])).await?;
    let mut connections: BTreeMap<Uuid, ConnectionDetails> = BTreeMap::new();
    for (snapshot_id, kinds) in &documents {
        if let Some(document) = kinds.get(CONNECTION_DOCUMENT) {
            let details: ConnectionDetails = serde_json::from_value(document.clone())
                .map_err(|error| ControlError::Schema(format!("connection document: {error}")))?;
            connections.insert(*snapshot_id, details);
        }
    }
    let pairs: Vec<(&RunRequest, Option<&ConnectionDetails>)> = requests
        .iter()
        .map(|request| (request, connections.get(&request.snapshot_id)))
        .collect();
    Ok((transaction, run_warehouses(&pairs)))
}

/// The warehouses run `run_id` builds on, from its own request and snapshot; none when it is gone.
pub(crate) async fn launched_run_warehouses(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, Vec<EffectiveWarehouse>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.first() else {
        return Ok((transaction, Vec::new()));
    };
    let request: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Schema(format!("stored run request: {error}")))?;
    requests_warehouses(transaction, &[request]).await
}

/// What a worker's start line adds about where it builds, such as ` on TRANSFORM_WH`; nothing for
/// an adapter without session warehouses.
#[must_use]
pub(crate) fn launch_words(warehouses: &[EffectiveWarehouse]) -> String {
    if warehouses.is_empty() {
        return String::new();
    }
    let mut names: Vec<&str> = Vec::new();
    for warehouse in warehouses {
        let name: &str = warehouse
            .warehouse
            .as_deref()
            .unwrap_or("the user's default warehouse");
        if !names.contains(&name) {
            names.push(name);
        }
    }
    format!(" on {}", names.join(", "))
}
