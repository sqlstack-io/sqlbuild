//! The owner of local launchers removes the snapshot file copies no run needs any more, at most once an hour.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::runs::main::history::snapshot_files_kept::snapshot_files_kept;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;

use crate::launchers::constants::PRUNE_INTERVAL_SECONDS;
use crate::launchers::models::Launchers;
use dagnet_cli::snapshot_files::main::prune_snapshot_files::prune_snapshot_files;

pub(in crate::launchers) async fn prune_worker_snapshots(
    (configuration, folder): (&Launchers, &'static str),
    (days, pruned_at): (u16, Option<Instant>),
    (store, lease): (&ControlStore, &SchedulerLease),
) -> Result<Option<Instant>, ControlError> {
    if pruned_at.is_some_and(|at| at.elapsed() < Duration::from_secs(PRUNE_INTERVAL_SECONDS)) {
        return Ok(pruned_at);
    }
    let locations: BTreeSet<(PathBuf, Uuid)> = configuration
        .local
        .iter()
        .map(|location| (location.project_dir.clone(), location.location_id))
        .collect();
    for (project_dir, location_id) in locations {
        dagnet_control::scheduler::main::entering::entering(
            "pruning worker snapshots for a location",
            Some(lease),
        );
        let kept: BTreeSet<Uuid> = snapshot_files_kept(store, location_id, days).await?;
        let pruned = tokio::task::spawn_blocking(move || {
            prune_snapshot_files(&project_dir.join(folder), location_id, &kept)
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
    Ok(Some(Instant::now()))
}
