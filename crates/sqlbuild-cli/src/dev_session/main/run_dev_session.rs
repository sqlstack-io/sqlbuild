//! Feed the `sqb dev` screen from the location child, open the warehouse in the foreground and act on keys.

use dagnet_commands::screen_text::models::WarehouseState;
use dagnet_server::declarations::main::list_triggers::list_triggers;
use dagnet_server::dev_events::models::DevControl;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::declarations::models::TriggerRecord;
use sqlbuild_orchestration::runs::main::listings::list_runs::list_runs;
use tokio::sync::watch;
use uuid::Uuid;

use crate::dev_session::_helpers::foreground::connect_in_foreground;
use crate::dev_session::_helpers::runs::feed_runs;
use crate::dev_session::_helpers::triggers::feed_triggers;
use crate::dev_session::constants::{CANCELLED_CONNECT, RUN_PAGE, WAREHOUSE_FAILED};
use crate::dev_session::models::{DevProject, RunFeed};
use crate::dev_stop::main::stop_switch::stop_switch;
use dagnet_commands::dev_screen::types::DevScreenParts;
use dagnet_commands::dev_session::models::LocationPipes;

/// Run until shutdown; the location child closing its output, or the first connection failing, is an error. A store read the session repeats, of runs on each poll or of triggers after each publication, warns once and carries on when it fails.
pub(crate) async fn run_dev_session(
    (screen, actions, keys): DevScreenParts,
    (pipes, dev): (LocationPipes, DevProject),
    (store, location_id, url): (ControlStore, Uuid, String),
    shutdown: watch::Receiver<bool>,
) -> Result<(), ControlError> {
    let startup = async {
        let state = connect_in_foreground(&screen, keys.as_deref(), &dev).await;
        if !matches!(state, WarehouseState::Connected { .. }) {
            return Err(ControlError::Invalid(WAREHOUSE_FAILED.into()));
        }
        stop_switch().mark_ready();
        Ok(Some(DevControl::Warehouse { connected: true }))
    };
    let store = &store;
    let target = dev.target.as_str();
    let published = |failing| async move {
        feed_triggers(
            failing,
            list_triggers::<TriggerRecord>(store, location_id, target).await,
        )
    };
    let runs = |feed: RunFeed| async move {
        feed_runs(
            feed,
            list_runs(store, (location_id, target), RUN_PAGE).await,
        )
    };
    dagnet_commands::dev_session::main::run_dev_session::run_dev_session(
        (screen.clone(), actions, url),
        (pipes, shutdown),
        (startup, CANCELLED_CONNECT),
        (published, runs),
    )
    .await
}
