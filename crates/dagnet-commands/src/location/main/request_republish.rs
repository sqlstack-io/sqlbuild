use crate::location::models::DevControlState;
use tokio::sync::watch;
/// Publish a new generation even when no input changed; `rediscover` calls every discover function again.
pub fn request_republish(controls: &watch::Sender<DevControlState>, rediscover: bool) {
    controls.send_modify(|state| {
        state.recompiles += 1;
        state.rediscovers += u64::from(rediscover);
    });
}
