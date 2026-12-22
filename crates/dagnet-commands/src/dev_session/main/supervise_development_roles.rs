use crate::dev_screen::models::ScreenMessage;
use crate::dev_session::_helpers::roles::role_ended;
use crate::dev_session::constants::ABORT_WAIT;
use crate::dev_session::models::DevRoles;
use dagnet_cli::dev_stop::constants::STOP_GRACE;
use dagnet_cli::dev_stop::models::{DevEnd, StopSwitch};
use tokio::sync::{mpsc::UnboundedSender, watch};
use tokio::time::Instant;
/// Wait for a stop request or a role to end; a requested stop, or a service failing after ready, cancels the runs in flight first. Then stop every role: each gets the grace period, then its processes are killed and the rest aborted.
pub async fn supervise_development_roles(
    mut roles: DevRoles,
    (stop, switch): (watch::Sender<bool>, &'static StopSwitch),
    (cancel, not_started): (impl Future<Output = ()>, impl FnOnce(String) -> DevEnd),
    messages: &UnboundedSender<ScreenMessage>,
) -> DevEnd {
    let end: DevEnd = tokio::select! {
        joined = roles.tasks.join_next_with_id() => role_ended(switch, not_started, joined, &roles.labels),
        reason = switch.requested() => DevEnd::Stopped(reason),
    };
    drop(messages.send(ScreenMessage::Stopping));
    if matches!(&end, DevEnd::Stopped(_) | DevEnd::Failed { .. }) {
        cancel.await;
    }
    stop.send_replace(true);
    switch.terminate_groups();
    let began: Instant = Instant::now();
    loop {
        match tokio::time::timeout_at(began + STOP_GRACE, roles.tasks.join_next_with_id()).await {
            Ok(Some(joined)) => {
                if let Ok((id, _)) = &joined
                    && let Some(label) = roles.labels.get(id)
                {
                    drop(messages.send(ScreenMessage::Stopped {
                        label: format!("Stopped {label}"),
                        elapsed: began.elapsed(),
                    }));
                }
            }
            Ok(None) => break,
            Err(_) => {
                switch.kill_all();
                roles.tasks.abort_all();
                while let Ok(Some(_)) =
                    tokio::time::timeout(ABORT_WAIT, roles.tasks.join_next()).await
                {
                }
                break;
            }
        }
    }
    end
}
