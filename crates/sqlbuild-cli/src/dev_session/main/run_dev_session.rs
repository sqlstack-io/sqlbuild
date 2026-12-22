//! Feed the `sqb dev` screen from the location child, open the warehouse in the foreground and act on keys.

use std::time::Duration;

use dagnet_commands::screen_text::models::WarehouseState;
use dagnet_server::dev_events::main::parse_dev_event::parse_dev_event;
use dagnet_server::dev_events::models::{DevControl, DevEvent};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::declarations::main::triggers::list_triggers::list_triggers;
use sqlbuild_orchestration::runs::main::listings::list_runs::list_runs;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;
use uuid::Uuid;

use crate::dev_session::_helpers::child::send_control;
use crate::dev_session::_helpers::foreground::connect_in_foreground;
use crate::dev_session::_helpers::runs::feed_runs;
use crate::dev_session::_helpers::triggers::feed_triggers;
use crate::dev_session::constants::{
    CANCELLED_CONNECT, LOCATION_STOPPED, RUN_PAGE, RUN_POLL, WAREHOUSE_FAILED,
};
use crate::dev_session::models::{DevProject, LocationPipes, RunFeed};
use crate::dev_session::types::Connecting;
use crate::dev_stop::main::stop_switch::stop_switch;
use dagnet_cli::dev_session::main::relay_logs::relay_logs;
use dagnet_cli::person_login::main::open_browser::open_browser;
use dagnet_commands::dev_screen::models::{ScreenAction, ScreenMessage};
use dagnet_commands::dev_screen::types::DevScreenParts;

/// Run until shutdown; the location child closing its output, or the first connection failing, is an error. A store read the session repeats, of runs on each poll or of triggers after each publication, warns once and carries on when it fails.
pub(crate) async fn run_dev_session(
    (screen, mut actions, keys): DevScreenParts,
    (pipes, dev): (LocationPipes, DevProject),
    (store, location_id, url): (ControlStore, Uuid, String),
    mut shutdown: watch::Receiver<bool>,
) -> Result<(), ControlError> {
    let LocationPipes {
        mut stdin,
        stdout,
        stderr,
    } = pipes;
    tokio::spawn(relay_logs(
        BufReader::new(stderr),
        screen.clone(),
        ScreenMessage::Log,
    ));
    let mut events = BufReader::new(stdout).lines();
    let mut feed: RunFeed = RunFeed::default();
    let mut triggers_failing: bool = false;
    let mut connected: Option<bool> = None;
    let mut connecting: Option<Connecting<'_>> = None;
    let mut poll = tokio::time::interval(RUN_POLL);
    let connect =
        || -> Connecting<'_> { Box::pin(connect_in_foreground(&screen, keys.as_deref(), &dev)) };
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    if connecting.take().is_some() {
                        drop(screen.send(ScreenMessage::Stopped {
                            label: CANCELLED_CONNECT.to_owned(),
                            elapsed: Duration::ZERO,
                        }));
                    }
                    return Ok(());
                }
            }
            line = events.next_line() => {
                let Some(line) = line? else {
                    if *shutdown.borrow() {
                        return Ok(());
                    }
                    return Err(ControlError::Invalid(LOCATION_STOPPED.into()));
                };
                let Some(event) = parse_dev_event(&line) else {
                    drop(screen.send(ScreenMessage::Log(line)));
                    continue;
                };
                if let DevEvent::Published { .. } = &event {
                    let messages;
                    (messages, triggers_failing) = feed_triggers(
                        triggers_failing,
                        list_triggers(&store, location_id, &dev.target).await,
                    );
                    for message in messages {
                        drop(screen.send(message));
                    }
                }
                let first: bool = matches!(event, DevEvent::Published { .. })
                    && connected.is_none()
                    && connecting.is_none();
                drop(screen.send(ScreenMessage::Child(event)));
                if first {
                    connecting = Some(connect());
                }
            }
            state = settle(&mut connecting), if connecting.is_some() => {
                connecting = None;
                let verdict: bool = matches!(state, WarehouseState::Connected { .. });
                if !verdict && connected.is_none() {
                    return Err(ControlError::Invalid(WAREHOUSE_FAILED.into()));
                }
                connected = Some(verdict);
                stop_switch().mark_ready();
                send_control(&mut stdin, DevControl::Warehouse { connected: verdict }).await?;
            }
            Some(action) = actions.recv() => match action {
                ScreenAction::OpenUi => drop(open_browser(&url)),
                ScreenAction::Recompile => send_control(&mut stdin, DevControl::Recompile).await?,
                ScreenAction::None => {}
            },
            _ = poll.tick(), if connected.is_some() => {
                let messages;
                (messages, feed) = feed_runs(
                    std::mem::take(&mut feed),
                    list_runs(&store, (location_id, &dev.target), RUN_PAGE).await,
                );
                for message in messages {
                    drop(screen.send(message));
                }
            }
        }
    }
}

/// The open connection's state once it settles; without one, never.
async fn settle(connecting: &mut Option<Connecting<'_>>) -> WarehouseState {
    match connecting {
        Some(future) => future.await,
        None => std::future::pending().await,
    }
}
