//! A person lists triggers only with view on every current node of the target; a sensor's source, which can hold warehouse SQL, needs view.sql there too.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::declarations::_helpers::documents::decode_declarations;
use crate::declarations::_helpers::reads::{latest_ticks_in, triggers_in};
use crate::declarations::_helpers::trigger_state::upcoming_times;
use crate::declarations::models::PersonTriggerRecord;
use crate::sensors::main::newest_ticks_in::newest_ticks_in;
use crate::sensors::main::sensor_failing::sensor_failing;
use crate::sensors::models::SensorFailing;
use crate::snapshots::constants::DECLARATIONS_DOCUMENT;
use crate::snapshots::main::reads::read_current_record::read_current_record;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::snapshots::main::write_sets::holds_on_nodes::holds_on_nodes;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listed_nodes::authorize_listed_nodes;
use dagnet_server::api::models::DefaultRole;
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
    let (transaction, _, current) = authorize_listed_nodes::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, triggers) = triggers_in(transaction, (location_id, target)).await?;
    let (transaction, ticks) = latest_ticks_in(transaction, (location_id, target)).await?;
    let sensors = triggers.iter().any(|trigger| trigger.job_key.is_none());
    let (transaction, mut newest) = match sensors {
        true => newest_ticks_in(transaction, (location_id, target)).await?,
        false => (transaction, BTreeMap::new()),
    };
    let (mut transaction, sql) = match sensors {
        true => {
            holds_on_nodes(
                transaction,
                credentials,
                (Action::ViewSql, location_id, target),
                current,
            )
            .await?
        }
        false => (transaction, false),
    };
    let mut failing: BTreeMap<Uuid, SensorFailing> = BTreeMap::new();
    for trigger in triggers.iter().filter(|trigger| trigger.job_key.is_none()) {
        let streak;
        (transaction, streak) = sensor_failing(transaction, trigger.trigger_id).await?;
        failing.extend(streak.map(|streak| (trigger.trigger_id, streak)));
    }
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let (transaction, documents) = match snapshot {
        Some(snapshot) => {
            read_snapshot_documents(
                transaction,
                snapshot.snapshot_id,
                Some(&[DECLARATIONS_DOCUMENT]),
            )
            .await?
        }
        None => (transaction, BTreeMap::new()),
    };
    commit(transaction).await?;
    let mut declarations = decode_declarations(&documents)?.triggers;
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
                declaration: match sql || trigger.job_key.is_some() {
                    true => declarations.remove(&trigger.name),
                    false => None,
                },
                trigger,
            })
        })
        .collect()
}
