//! Sensor publication through DagNet's, which keeps operator overrides and cursor history across deployments; a source sensor whose cursor this deployment started is then given what its source already holds.

use crate::declarations::models::Definitions;
use crate::sensors::_helpers::events::sources::deliver_current_source_events;
use crate::sensors::models::SensorCondition;
use dagnet_server::platform::models::SnapshotRecord;
use dagnet_server::sensors::models::EventScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

pub(crate) async fn publish_sensors(
    transaction: ControlTransaction,
    snapshot: &SnapshotRecord,
    definitions: &Definitions,
) -> Result<ControlTransaction, ControlError> {
    let (mut transaction, started) =
        dagnet_server::sensors::main::publish_sensors::publish_sensors(
            transaction,
            snapshot,
            &definitions.sensors,
        )
        .await?;
    let sources: Vec<_> = started
        .into_iter()
        .filter_map(|(name, trigger_id)| {
            let condition = definitions.sensors.get(name)?.when.as_ref()?;
            matches!(
                condition,
                SensorCondition::SourceNewData { .. } | SensorCondition::SourceStale { .. }
            )
            .then_some((trigger_id, condition))
        })
        .collect();
    if let Some(&(trigger_id, _)) = sources.first() {
        let scope = EventScope {
            trigger_id,
            location_id: snapshot.location_id,
            target: &snapshot.target,
            snapshot_id: snapshot.snapshot_id,
            origin: None,
        };
        transaction = deliver_current_source_events(transaction, scope, &sources).await?;
    }
    Ok(transaction)
}
