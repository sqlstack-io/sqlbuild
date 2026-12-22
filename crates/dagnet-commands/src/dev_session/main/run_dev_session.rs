use crate::dev_screen::models::{ScreenAction, ScreenMessage};
use crate::dev_session::_helpers::child::send_control;
use crate::dev_session::constants::{LOCATION_STOPPED, RUN_POLL};
use crate::dev_session::models::LocationPipes;
use dagnet_cli::dev_session::main::relay_logs::relay_logs;
use dagnet_cli::person_login::main::open_browser::open_browser;
use dagnet_server::dev_events::main::parse_dev_event::parse_dev_event;
use dagnet_server::dev_events::models::{DevControl, DevEvent};
use dagnet_store::store::errors::ControlError;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{
    mpsc::{UnboundedReceiver, UnboundedSender},
    watch,
};

/// Start the host check after the first publication, keeping keys and child output responsive until shutdown.
pub async fn run_dev_session<F: Default, P, R>(
    (screen, mut actions, url): (
        UnboundedSender<ScreenMessage>,
        UnboundedReceiver<ScreenAction>,
        String,
    ),
    (pipes, mut shutdown): (LocationPipes, watch::Receiver<bool>),
    (startup, cancelled): (
        impl Future<Output = Result<Option<DevControl>, ControlError>> + Send,
        &str,
    ),
    (published, runs): (impl Fn(bool) -> P, impl Fn(F) -> R),
) -> Result<(), ControlError>
where
    P: Future<Output = (Vec<ScreenMessage>, bool)>,
    R: Future<Output = (Vec<ScreenMessage>, F)>,
{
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
    let mut ready = false;
    let mut startup = Box::pin(startup);
    let mut connecting = false;
    let mut failing = false;
    let mut feed = F::default();
    let mut poll = tokio::time::interval(RUN_POLL);
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    if connecting {
                        drop(screen.send(ScreenMessage::Stopped {
                            label: cancelled.to_owned(),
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
                    (messages, failing) = published(failing).await;
                    for message in messages {
                        drop(screen.send(message));
                    }
                    connecting = !ready;
                }
                drop(screen.send(ScreenMessage::Child(event)));
            }
            state = &mut startup, if connecting => {
                connecting = false;
                if let Some(control) = state? {
                    send_control(&mut stdin, control).await?;
                }
                ready = true;
            }
            Some(action) = actions.recv() => match action {
                ScreenAction::OpenUi => drop(open_browser(&url)),
                ScreenAction::Recompile => send_control(&mut stdin, DevControl::Recompile).await?,
                ScreenAction::None => {}
            },
            _ = poll.tick(), if ready => {
                let messages;
                (messages, feed) = runs(std::mem::take(&mut feed)).await;
                for message in messages {
                    drop(screen.send(message));
                }
            }
        }
    }
}
