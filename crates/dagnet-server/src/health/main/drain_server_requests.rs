//! Let a stopping server's request writer finish before the server reports that it stopped.

use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::health::constants::SERVER_REQUEST_DRAIN;

/// Wait for `writer`, whose queue closed with the server's router, to store the requests still queued, up to `SERVER_REQUEST_DRAIN`; past that, `stop` it, and it counts and logs the requests it did not store as dropped. Either way it has finished, and logged its drops, when this returns; only a PostgreSQL rollback of a long writer hold it abandoned finishes in the background. Dropping this future aborts the writer.
pub(crate) async fn drain_server_requests((mut writer, stop): (JoinSet<()>, watch::Sender<bool>)) {
    if tokio::time::timeout(SERVER_REQUEST_DRAIN, writer.join_next())
        .await
        .is_err()
    {
        stop.send_replace(true);
        drop(writer.join_next().await);
    }
}
