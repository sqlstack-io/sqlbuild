//! Start sending this process's run output to the server, on a thread with its own HTTP client.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::worker::constants::CONTROL_GRACE_VARIABLE;
use crate::worker::errors::WorkerError;
use crate::worker::models::WorkerClient;
use dagnet_server::run_output::models::RunOutputUploader;

/// Every byte captured from now on is sent under `client`'s claim until `finish_output_upload`; while the server is unreachable, batches wait for at most `grace` or until `lost` is set.
pub fn start_output_upload(
    client: &WorkerClient,
    (grace, lost): (Duration, Arc<AtomicBool>),
) -> Result<Arc<RunOutputUploader>, WorkerError> {
    dagnet_server::run_output::main::start_output_upload::start_output_upload(
        (&client.0, "sqlbuild-run-output"),
        CONTROL_GRACE_VARIABLE,
        (grace, lost),
    )
}
