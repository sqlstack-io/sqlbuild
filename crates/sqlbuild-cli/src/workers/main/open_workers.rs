//! Open the installation's process owner before accepting scheduler work.

use std::time::Duration;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

use crate::workers::_helpers::configuration::check_executable_releases;
use crate::workers::models::Workers;
use dagnet_server::launchers::models::Launchers;

/// Validate the configured launchers and that each local one runs this release, then resolve each location name in the opened store.
pub(crate) async fn open_workers(
    store: &ControlStore,
    mut configuration: Launchers,
    (control_variable, scheduler_enabled, snapshot_files_days): (String, bool, u16),
    max_cancel_grace: Duration,
) -> Result<Workers, ControlError> {
    configuration.validate_configuration(scheduler_enabled)?;
    check_executable_releases(&configuration).await?;
    configuration.resolve_locations(store, "sqb").await?;
    Ok(Workers {
        configuration,
        active: Vec::new(),
        control_variable,
        recovered_epoch: None,
        snapshot_files: (snapshot_files_days, None),
        max_cancel_grace,
    })
}
