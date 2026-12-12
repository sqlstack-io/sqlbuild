//! Open the installation's process owner before accepting scheduler work.

use std::time::Duration;

use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::ControlStore;

use crate::workers::_helpers::configuration::{
    check_executable_releases, resolve_locations, validate_configuration,
};
use crate::workers::models::{Launchers, Workers};

/// Validate the configured launchers and that each local one runs this release, then resolve each location name in the opened store.
pub(crate) async fn open_workers(
    store: &ControlStore,
    mut configuration: Launchers,
    (control_variable, scheduler_enabled, snapshot_files_days): (String, bool, u16),
    max_cancel_grace: Duration,
) -> Result<Workers, ControlError> {
    validate_configuration(&configuration, scheduler_enabled)?;
    check_executable_releases(&configuration).await?;
    resolve_locations(store, &mut configuration).await?;
    Ok(Workers {
        configuration,
        active: Vec::new(),
        control_variable,
        recovered_epoch: None,
        snapshot_files: (snapshot_files_days, None),
        max_cancel_grace,
    })
}
