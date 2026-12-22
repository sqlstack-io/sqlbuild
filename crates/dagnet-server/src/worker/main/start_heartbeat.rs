//! Keep heartbeat requests independent from execution and report readiness before the worker starts.
use crate::worker::constants::HEARTBEAT_INTERVAL;
use crate::worker::models::WorkerConnection;
use crate::worker::types::{HeartbeatSignals, HeartbeatThread};
use dagnet_api::api::errors::ClientError;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub fn start_heartbeat<
    T: serde::de::DeserializeOwned,
    E: From<ClientError> + From<std::io::Error> + Send + 'static,
>(
    (client, name): (WorkerConnection, &str),
    signal: HeartbeatSignals,
    grace: Duration,
    observe: impl Fn(T) + Send + 'static,
) -> Result<HeartbeatThread<E>, std::io::Error> {
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let (ready, started) = tokio::sync::oneshot::channel();
    let thread = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = ready.send(Err(E::from(error)));
                    return;
                }
            };
            runtime.block_on(async move {
                let heartbeat = match client.independent() {
                    Ok(connection) => connection,
                    Err(error) => {
                        let _ = ready.send(Err(E::from(error)));
                        return;
                    }
                };
                let _ = ready.send(Ok(()));
                heartbeat_loop(heartbeat, signal, observe, (stopping, grace)).await;
            });
            runtime.shutdown_timeout(Duration::from_secs(1));
        })?;
    Ok((stop, thread, started))
}
/// Heartbeat every interval. Once none has reached the server for `grace`, mark control lost and cancel the session, so the build cancels its statements and starts nothing more before the server's silence limit.
async fn heartbeat_loop<T: serde::de::DeserializeOwned>(
    client: WorkerConnection,
    (cancelled, lost, lost_contact): HeartbeatSignals,
    observe: impl Fn(T),
    (mut stop, grace): (tokio::sync::watch::Receiver<bool>, Duration),
) {
    let mut interval = tokio::time::interval(HEARTBEAT_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut contact = Instant::now();
    loop {
        tokio::select! {
            biased;
            _ = stop.changed() => return,
            _ = interval.tick() => {}
        }
        let result = tokio::select! {
            biased;
            _ = stop.changed() => return,
            result = client.heartbeat() => result,
        };
        match result {
            Ok(heartbeat) => {
                contact = Instant::now();
                observe(heartbeat);
            }
            Err(ClientError::Rejected(status))
                if matches!(status.as_u16(), 401 | 403 | 404 | 410) =>
            {
                cancelled.store(true, Ordering::Release);
                return;
            }
            Err(_) if contact.elapsed() >= grace => {
                if !cancelled.swap(true, Ordering::AcqRel) {
                    let _ = lost_contact.set(contact);
                    lost.store(true, Ordering::Release);
                }
                return;
            }
            Err(_) => {}
        }
    }
}
