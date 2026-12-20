//! One LISTEN session's relay: its notifications, its own liveness probes, and when it must be replaced.

use std::time::Duration;

use serde::de::DeserializeOwned;
use tokio::sync::broadcast;

use crate::causes::main::control_outage::control_outage;
use crate::store::_helpers::database::prefixed;
use crate::store::errors::ControlError;
use crate::store::models::PostgresStore;

/// Relays `listener`'s notifications until it must be replaced: whether it received any, and why it ended when that is worth logging. The pending receive owns the listener, so it is never cancelled mid-message.
pub(crate) async fn watch_listener<M>(
    pool: &PostgresStore,
    (listener, sender): (sqlx_postgres::PgListener, &broadcast::Sender<M>),
    ((interval, deadline), resync): ((Duration, Duration), &M),
) -> (bool, Option<String>)
where
    M: DeserializeOwned + Clone,
{
    let probes_channel = format!("{}changes_probe_", pool.host.prefix);
    let mut pending = Box::pin(next_notification(listener));
    let mut probes = tokio::time::interval_at(tokio::time::Instant::now() + interval, interval);
    probes.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut awaiting: Option<tokio::time::Instant> = None;
    let mut received = false;
    loop {
        let missed = async {
            match awaiting {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            (listener, notification) = &mut pending => match notification {
                Ok(Some(notification)) => {
                    pending = Box::pin(next_notification(listener));
                    awaiting = None;
                    received = true;
                    if notification.channel().starts_with(&probes_channel) {
                        continue;
                    }
                    let message = serde_json::from_str(notification.payload()).unwrap_or_else(|error| {
                        eprintln!("Change notifications skipped a notification this server can't read, and observers refetch: {error}");
                        resync.clone()
                    });
                    let _ = sender.send(message);
                }
                Ok(None) => {
                    pending = Box::pin(next_notification(listener));
                    let _ = sender.send(resync.clone());
                }
                Err(error) => {
                    let error = ControlError::Database(error);
                    return (
                        received,
                        (!control_outage(&error)).then(|| format!("the session failed: {error}")),
                    );
                }
            },
            _ = probes.tick(), if awaiting.is_none() => {
                if send_probe(pool, deadline).await {
                    awaiting = Some(tokio::time::Instant::now() + deadline);
                }
            }
            () = missed => {
                let _ = sender.send(resync.clone());
                return (
                    received,
                    Some(format!("the session missed its own notification for {} s", deadline.as_secs())),
                );
            }
        }
    }
}

/// `listener`'s next notification, or `None` when its session was lost and opens again, with the listener handed back.
pub(crate) async fn next_notification(
    mut listener: sqlx_postgres::PgListener,
) -> (
    sqlx_postgres::PgListener,
    Result<Option<sqlx_postgres::PgNotification>, sqlx_core::Error>,
) {
    let notification = listener.try_recv().await;
    (listener, notification)
}

/// Whether the change relay's liveness notification was sent within `deadline`; an unsent probe says nothing about the LISTEN session.
pub(crate) async fn send_probe(pool: &PostgresStore, deadline: Duration) -> bool {
    let probe = prefixed(
        "SELECT pg_notify('{prefix}changes_probe_' || md5(current_schema()), '')",
        pool.host.prefix,
    );
    matches!(
        tokio::time::timeout(
            deadline,
            sqlx_core::query::query(&probe).execute(&pool.pool),
        )
        .await,
        Ok(Ok(_))
    )
}
