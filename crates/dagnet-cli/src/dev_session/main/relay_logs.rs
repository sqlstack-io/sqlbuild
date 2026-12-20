use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc::UnboundedSender;

/// The child's log lines, kept for `l`.
pub async fn relay_logs<M>(
    stderr: BufReader<tokio::process::ChildStderr>,
    screen: UnboundedSender<M>,
    log: fn(String) -> M,
) {
    let mut lines = stderr.lines();
    while let Ok(Some(line)) = lines.next_line().await {
        drop(screen.send(log(line)));
    }
}
