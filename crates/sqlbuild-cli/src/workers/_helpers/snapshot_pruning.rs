//! The owner of local launchers removes the snapshot file copies no run needs any more, at most once an hour.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::snapshots::main::reads::snapshot_files_kept::snapshot_files_kept;
use uuid::Uuid;

use crate::snapshot_files::constants::{PRUNE_INTERVAL_SECONDS, SNAPSHOT_FILES_DIRECTORY};
use crate::workers::models::Workers;
use dagnet_cli::snapshot_files::main::prune_snapshot_files::prune_snapshot_files;

impl Workers {
    /// A copy that cannot be removed is reported and tried again at the next prune.
    pub(in crate::workers) async fn prune_snapshot_files(
        &mut self,
        store: &ControlStore,
        lease: &SchedulerLease,
    ) -> Result<(), ControlError> {
        let (days, pruned_at) = self.snapshot_files;
        if pruned_at.is_some_and(|at| at.elapsed() < Duration::from_secs(PRUNE_INTERVAL_SECONDS)) {
            return Ok(());
        }
        let locations: BTreeSet<(PathBuf, Uuid)> = self
            .configuration
            .local
            .iter()
            .map(|location| (location.project_dir.clone(), location.location_id))
            .collect();
        for (project_dir, location_id) in locations {
            sqlbuild_orchestration::scheduler::types::RunLauncher::entering(
                self,
                "pruning worker snapshots for a location",
                Some(lease),
            );
            let kept: BTreeSet<Uuid> = snapshot_files_kept(store, location_id, days).await?;
            let pruned = tokio::task::spawn_blocking(move || {
                prune_snapshot_files(
                    &project_dir.join(SNAPSHOT_FILES_DIRECTORY),
                    location_id,
                    &kept,
                )
            })
            .await
            .map_err(std::io::Error::other)
            .and_then(|pruned| pruned);
            if let Err(error) = pruned {
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Snapshot file copies of location {location_id} could not be pruned; a later prune retries: {error}"
                ));
            }
        }
        self.snapshot_files.1 = Some(Instant::now());
        Ok(())
    }
}
