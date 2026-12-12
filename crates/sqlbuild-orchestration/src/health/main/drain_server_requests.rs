//! Let a stopping server's Recall writer finish before the server reports that it stopped.

use tokio::task::JoinHandle;

use crate::health::constants::SERVER_REQUEST_DRAIN;

/// Wait for `writer`, whose queue closed with the server's router, to store the requests still queued, up to `SERVER_REQUEST_DRAIN`, then stop it; either way it has finished, and logged what it will, when this returns.
pub(crate) async fn drain_server_requests(mut writer: JoinHandle<()>) {
    if tokio::time::timeout(SERVER_REQUEST_DRAIN, &mut writer)
        .await
        .is_err()
    {
        writer.abort();
        drop(writer.await);
    }
}
