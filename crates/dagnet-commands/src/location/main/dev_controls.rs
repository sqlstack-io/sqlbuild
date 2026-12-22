use crate::location::main::request_republish::request_republish;
use crate::location::models::DevControlState;
use dagnet_server::dev_events::main::parse_dev_control::parse_dev_control;
use dagnet_server::dev_events::models::DevControl;
use tokio::sync::watch;
/// `dev`'s control lines from stdin; outside `dev`, a fixed connected state. `dev` holds stdin open while it lives, so its end, even after `dev` was killed, stops the location as SIGTERM does.
#[must_use]
pub fn dev_controls(
    dev_events: bool,
) -> (
    watch::Sender<DevControlState>,
    watch::Receiver<DevControlState>,
) {
    let (sender, receiver) = watch::channel(DevControlState {
        warehouse: (!dev_events).then_some(true),
        recompiles: 0,
        rediscovers: 0,
    });
    let republisher: watch::Sender<DevControlState> = sender.clone();
    if dev_events {
        tokio::task::spawn_blocking(move || {
            for line in std::io::stdin().lines().map_while(Result::ok) {
                match parse_dev_control(&line) {
                    Some(DevControl::Warehouse { connected }) => {
                        sender.send_modify(|state| state.warehouse = Some(connected));
                    }
                    Some(DevControl::Recompile) => request_republish(&sender, true),
                    None => {}
                }
            }
            #[cfg(unix)]
            let _ = rustix::process::kill_process(
                rustix::process::getpid(),
                rustix::process::Signal::TERM,
            );
        });
    }
    (republisher, receiver)
}
