//! The warehouse a job's `warehouse` setting names on one target.

use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_config::command_connection::errors::CommandConnectionError;
use sqlbuild_config::command_connection::main::job_named_warehouse::job_named_warehouse;
use sqlbuild_config::command_connection::models::AuthoredWarehouse;

use crate::contracts::main::target_warehouse_names::target_warehouse_names;

/// The warehouse `job`'s `warehouse` setting (`value`, `None` when not text) names on `target_name`, through its `[targets.<target>.warehouses]` in both configs; the inner error is C261 for a bad value, a name the target does not define, or no target.
pub fn job_target_warehouse(
    configs: (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    target_name: Option<&str>,
    (job, value): (&str, Option<&str>),
) -> PyResult<Result<AuthoredWarehouse, CommandConnectionError>> {
    let Some(target_name) = target_name else {
        return Ok(job_named_warehouse(job, value, None));
    };
    let names = target_warehouse_names(configs, target_name)?;
    Ok(job_named_warehouse(job, value, Some((target_name, &names))))
}
