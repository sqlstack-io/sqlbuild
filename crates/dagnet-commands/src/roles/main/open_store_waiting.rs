use crate::argv::models::Stream;
use crate::roles::constants::{OPENING_STORE, STORE_READY, STORE_RETRY_FIRST, STORE_RETRY_MAX};
use crate::terminal::main::write_output::write_output;
use chrono::Utc;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::causes::main::control_cause::control_cause;
use dagnet_store::causes::main::control_target::control_target;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// Open and migrate the server's store with `connections` connections, retrying while the database can't be reached and recording why in `health`.
pub async fn open_store_waiting(
    health: &ServerHealth,
    url: &str,
    connections: u32,
    open: impl AsyncFn() -> Result<ControlStore, ControlError>,
) -> Result<ControlStore, ControlError> {
    let target = control_target(url, connections);
    health.set_target(target.clone());
    drop(write_output(&[(Stream::Stderr, OPENING_STORE)]));
    let mut wait = STORE_RETRY_FIRST;
    loop {
        let error = match open().await {
            Ok(store) => {
                drop(write_output(&[(Stream::Stderr, STORE_READY)]));
                return Ok(store);
            }
            Err(error) => error,
        };
        let Some(cause) = control_cause(&error, (&target, false)) else {
            return Err(error);
        };
        let detail = cause.chain.join(": ");
        if !error.transient() {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("{}: {detail}\n", cause.message),
            )]));
            return Err(error);
        }
        health.control_failed(&cause, (Utc::now(), None));
        drop(write_output(&[(
            Stream::Stderr,
            &format!(
                "{} ({detail}); retrying in {} s\n",
                cause.message,
                wait.as_secs()
            ),
        )]));
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(STORE_RETRY_MAX);
    }
}
