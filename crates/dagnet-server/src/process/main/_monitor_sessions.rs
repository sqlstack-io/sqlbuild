//! Report cutoffs independently of the read-only health probe so a blocked writer cannot stall it.
use crate::health::constants::HEALTH_PROBE_INTERVAL;
use crate::health::main::report_session_cut_offs::report_session_cut_offs;
use crate::health::models::ServerHealth;
use dagnet_store::causes::main::control_cause::control_cause;
use dagnet_store::causes::main::log_cause::log_cause;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction};
use dagnet_store::store_notes::models::SessionCutOff;
use uuid::Uuid;

pub(in crate::process) async fn monitor_sessions<
    F: Future<Output = Result<ControlTransaction, ControlError>>,
>(
    store: ControlStore,
    health: ServerHealth,
    mut stopped: tokio::sync::watch::Receiver<bool>,
    observe: impl Fn(ControlTransaction, Uuid, &SessionCutOff) -> F,
) -> Result<(), ControlError> {
    while !*stopped.borrow() {
        if let Err(error) = report_session_cut_offs(&store, &health, &observe).await
            && let Some(cause) = control_cause(&error, (&Default::default(), false))
        {
            log_cause(None, &health.locate(cause));
        }
        tokio::select! {
            () = tokio::time::sleep(HEALTH_PROBE_INTERVAL) => {},
            changed = stopped.changed() => if changed.is_err() { break },
        }
    }
    Ok(())
}
