//! A job's or a run's own warehouse as a person reads it: the warehouse its name means on the published target.

use crate::snapshots::constants::{BUILD_WAREHOUSE_GROUP, JOB_WAREHOUSE_SETTING};
use crate::snapshots::models::{ConnectionDetails, EffectiveWarehouse, WarehouseOrigin};

/// The build warehouse `value` sets for `job`, looked up in `connection`'s names; a value no name matches, as in a publication that predates names, shows as itself.
#[must_use]
pub(crate) fn named_warehouse(
    value: &str,
    (job, origin): (Option<&str>, WarehouseOrigin),
    connection: Option<&ConnectionDetails>,
) -> EffectiveWarehouse {
    let meant: Option<&String> = connection.and_then(|details| details.names.get(value));
    EffectiveWarehouse {
        group: BUILD_WAREHOUSE_GROUP.to_owned(),
        job: job.map(String::from),
        warehouse: Some(meant.map_or(value, String::as_str).to_owned()),
        name: meant.map(|_| value.to_owned()),
        origin,
        setting: Some(match origin {
            WarehouseOrigin::Request => "--warehouse".to_owned(),
            _ => format!("[settings] {JOB_WAREHOUSE_SETTING}"),
        }),
        environment: Vec::new(),
    }
}
