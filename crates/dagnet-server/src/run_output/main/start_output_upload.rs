//! Start sending this process's run output to the server, on a thread with its own HTTP client.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::run_output::_helpers::worker::upload::{attached, send_batches};
use crate::run_output::models::{RunOutputUploader, UploadShared};
use crate::worker::models::WorkerConnection;
use dagnet_api::api::errors::ClientError;

/// Every byte captured from now on is sent under `client`'s claim until `finish_output_upload`; while the server is unreachable, batches wait for at most `grace` or until `lost` is set.
pub fn start_output_upload<E: From<ClientError> + From<std::io::Error>>(
    (client, name): (&WorkerConnection, &str),
    variable: &'static str,
    (grace, lost): (Duration, Arc<AtomicBool>),
) -> Result<Arc<RunOutputUploader>, E> {
    let shared: Arc<UploadShared> = Arc::new(UploadShared {
        grace,
        lost,
        ..UploadShared::default()
    });
    let sending: Arc<UploadShared> = Arc::clone(&shared);
    let sender = client.sender_thread::<E>(name, move |client, runtime| {
        send_batches((&sending, variable), &client, runtime);
    })?;
    let uploader = Arc::new(RunOutputUploader {
        shared,
        sender: Mutex::new(Some(sender)),
    });
    *attached() = Some(Arc::clone(&uploader));
    Ok(uploader)
}
