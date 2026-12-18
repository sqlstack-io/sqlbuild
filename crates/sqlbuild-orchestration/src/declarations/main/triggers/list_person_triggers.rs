//! A person lists triggers only with view on every current node of the target.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::authorization::main::decisions::authorize_listing::authorize_listing;
use crate::authorization::models::DefaultRole;
use crate::declarations::_helpers::reads::{latest_ticks_in, triggers_in};
use crate::declarations::_helpers::trigger_state::upcoming_times;
use crate::declarations::models::PersonTriggerRecord;
use crate::sensors::main::newest_ticks_in::newest_ticks_in;
use crate::sensors::main::sensor_failing::sensor_failing;
use crate::sensors::models::SensorFailing;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn list_person_triggers(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<Vec<PersonTriggerRecord>, ControlError> {
    let (transaction, _) = authorize_listing(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, triggers) = triggers_in(transaction, (location_id, target)).await?;
    let (transaction, ticks) = latest_ticks_in(transaction, (location_id, target)).await?;
    let (mut transaction, mut newest) =
        match triggers.iter().any(|trigger| trigger.job_key.is_none()) {
            true => newest_ticks_in(transaction, (location_id, target)).await?,
            false => (transaction, BTreeMap::new()),
        };
    let mut failing: BTreeMap<Uuid, SensorFailing> = BTreeMap::new();
    for trigger in triggers.iter().filter(|trigger| trigger.job_key.is_none()) {
        let streak;
        (transaction, streak) = sensor_failing(transaction, trigger.trigger_id).await?;
        failing.extend(streak.map(|streak| (trigger.trigger_id, streak)));
    }
    commit(transaction).await?;
    let mut latest: BTreeMap<Uuid, _> = ticks
        .into_iter()
        .map(|tick| (tick.trigger_id, tick))
        .collect();
    triggers
        .into_iter()
        .map(|trigger| {
            Ok(PersonTriggerRecord {
                latest_tick: latest.remove(&trigger.trigger_id),
                latest_sensor_tick: newest.remove(&trigger.trigger_id),
                sensor_failing: failing.remove(&trigger.trigger_id),
                upcoming: upcoming_times(&trigger.definition_json, trigger.next_due_at)?,
                trigger,
            })
        })
        .collect()
}
