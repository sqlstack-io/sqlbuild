//! Open the installation's process owner before accepting scheduler work.

use std::time::Duration;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

use crate::snapshot_files::types::Workers;
use dagnet_server::sandbox_workers::main::check_executable_releases::check_executable_releases;
use dagnet_server::sandbox_workers::models::SandboxWorkers;

/// Validate the configured launchers and that each local one runs this release, then resolve each location name in the opened store.
pub(crate) async fn open_workers(
    store: &ControlStore,
    mut configuration: SandboxWorkers,
    (control_variable, scheduler_enabled, snapshot_files_days): (String, bool, u16),
    max_cancel_grace: Duration,
) -> Result<Workers, ControlError> {
    configuration.validate_configuration(scheduler_enabled)?;
    check_executable_releases(
        &configuration,
        ("SQLBuild", "sqb ", env!("CARGO_PKG_VERSION")),
    )
    .await?;
    configuration.resolve_locations(store, "sqb").await?;
    Ok(Workers::new(
        configuration,
        control_variable,
        (snapshot_files_days, max_cancel_grace),
    ))
}
