//! Hand bytes a process stream accepted to this process's run output, under the node running on this thread.

use crate::run_output::_helpers::worker::upload::{OUTPUT_NODE, attached, read_now};
use dagnet_server::run_output::models::OutputStream;

/// Never waits: call it under the lock that orders output, then `wait_for_output_room` outside it; a no-op outside a worker.
pub fn forward_output(stream: OutputStream, data: &[u8]) {
    let Some(uploader) = attached().clone() else {
        return;
    };
    let node: String = OUTPUT_NODE
        .with(|node| node.borrow().clone())
        .unwrap_or_default();
    let read_at = read_now();
    uploader
        .shared
        .locked()
        .append((node, stream), (data, read_at));
    uploader.shared.wake.notify_all();
}
