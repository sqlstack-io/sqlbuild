//! Person authorizations take turns: each holds every node key of the snapshot until it ends.

use tokio::sync::{Semaphore, SemaphorePermit};

use crate::store::errors::ControlError;

/// Wait for one of the server's authorization permits; a person's authorization holds every node key of the snapshot until it ends.
pub(crate) async fn authorization_turn(
    permits: &Semaphore,
) -> Result<SemaphorePermit<'_>, ControlError> {
    permits
        .acquire()
        .await
        .map_err(|_| ControlError::Invalid("node state authorization closed".into()))
}
