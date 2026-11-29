//! The warehouses a run connects with, derived from its frozen request and its snapshot's published connection.

use crate::runs::models::{RunKind, RunRequest};
use crate::snapshots::constants::{BUILD_WAREHOUSE_GROUP, JOB_WAREHOUSE_SETTING};
use crate::snapshots::models::{ConnectionDetails, EffectiveWarehouse, WarehouseOrigin};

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
/// nodes run on its own and the rest on the target's `build` warehouse. Group runs pass each
/// member's request; the result names each warehouse once per job.
pub(crate) fn run_warehouses(
    requests: &[RunRequest],
    connection: Option<&ConnectionDetails>,
) -> Vec<EffectiveWarehouse> {
    let build: Option<&EffectiveWarehouse> = connection.and_then(|details| {
        details
            .warehouses
            .iter()
            .find(|warehouse| warehouse.group == BUILD_WAREHOUSE_GROUP && warehouse.job.is_none())
    });
    let mut used: Vec<EffectiveWarehouse> = Vec::new();
    for request in requests {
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
