//! The servers that checked in recently, each from its newest heartbeat.

use std::collections::BTreeSet;

use chrono::TimeDelta;
use uuid::Uuid;

use crate::platform::_helpers::health::event_history::read_event;
use crate::platform::constants::SERVER_LISTED_SECONDS;
use crate::platform::models::{PlatformEvent, ServerCheckIn, StoredPlatformEvent};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Newest first, from heartbeats the servers wrote; one unseen for `SERVER_LISTED_SECONDS` drops off.
pub(crate) async fn recent_servers(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, Vec<ServerCheckIn>), ControlError> {
    let since = transaction.now - TimeDelta::seconds(SERVER_LISTED_SECONDS);
    let (transaction, rows): (ControlTransaction, Vec<StoredPlatformEvent>) = query_records(
        transaction,
        "SELECT storage_id,event_id,occurred_at,event_type,payload FROM recall_events \
         WHERE producer='platform' AND invocation_id LIKE 'platform/%' AND event_type='platform_heartbeat' \
         AND occurred_at>=$1 ORDER BY occurred_at DESC, storage_id DESC",
        vec![Parameter::Time(since)],
    )
    .await?;
    let mut seen: BTreeSet<Uuid> = BTreeSet::new();
    let mut servers: Vec<ServerCheckIn> = Vec::new();
    for row in rows {
        let storage_id = row.storage_id;
        let envelope = read_event(row).map_err(|_| {
            ControlError::Invalid(format!("server heartbeat {storage_id} can't be read"))
        })?;
        let PlatformEvent::Heartbeat {
            replica_id,
            scheduler,
            version,
            ..
        } = envelope.payload.platform
        else {
            return Err(ControlError::Invalid(format!(
                "server heartbeat {storage_id} holds another kind of event"
            )));
        };
        if seen.insert(replica_id) {
            servers.push(ServerCheckIn {
                server_id: replica_id,
                last_seen_at: envelope.occurred_at,
                scheduler,
                version,
            });
        }
    }
    Ok((transaction, servers))
}
