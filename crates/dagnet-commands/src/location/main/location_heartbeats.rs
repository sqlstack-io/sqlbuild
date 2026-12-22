use dagnet_store::store::errors::ControlError;
use std::future::Future;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
pub async fn location_heartbeats<F: Future<Output = ()>>(
    report: impl Fn() -> F,
) -> Result<(), ControlError> {
    let mut clock = tokio::time::interval(Duration::from_secs(30));
    clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        clock.tick().await;
        report().await;
    }
}
