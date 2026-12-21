//! Report the sessions the control database cut off: the control database reads as failing, and each becomes a platform event alerts can act on.
use crate::platform::_helpers::health::observations::observe_cut_off;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
/// Log and record every session cut off since the last report; `true` when there was one, so the probe leaves the control database failing until the next round.
pub async fn report_session_cut_offs(
    store: &ControlStore,
    health: &ServerHealth,
) -> Result<bool, ControlError> {
    dagnet_server::health::main::report_session_cut_offs::report_session_cut_offs(
        store,
        health,
        observe_cut_off,
    )
    .await
}
