use crate::runs::constants::{
    CANCEL_REQUESTED_EVENT, FORCE_CANCEL_REQUESTED_EVENT, NODES_PER_STATEMENT,
};
use crate::runs::models::Cancellation;
use crate::runs::types::StopEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use uuid::Uuid;
/// The cancel request of each of `run_ids` that has one, by run; a run takes only its first, or the first force of it.
pub async fn cancellations<E: StopEvent>(
    mut transaction: ControlTransaction,
    run_ids: &[Uuid],
) -> Result<(ControlTransaction, BTreeMap<Uuid, Cancellation>), ControlError> {
    let invocations: Vec<String> = run_ids
        .iter()
        .map(|run_id| format!("scheduler/{run_id}"))
        .collect();
    let mut requested: BTreeMap<Uuid, (String, String, bool)> = BTreeMap::new();
    for chunk in invocations.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT payload FROM recall_events WHERE event_type IN ($1, $2) AND invocation_id IN ({}) ORDER BY storage_id",
                Parameter::placeholders(3..=chunk.len() + 2)
            ),
            [CANCEL_REQUESTED_EVENT, FORCE_CANCEL_REQUESTED_EVENT]
                .map(|event| Parameter::Text(event.into()))
                .into_iter()
                .chain(chunk.iter().cloned().map(Parameter::Text))
                .collect(),
        )
        .await?;
        for row in rows {
            let payload: serde_json::Value = match &row["payload"] {
                serde_json::Value::String(text) => serde_json::from_str(text)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?,
                other => other.clone(),
            };
            let request: E = serde_json::from_value(payload["change"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            if let Some((id, (actor, reason, forced))) = request.cancellation()
                && requested
                    .get(&id)
                    .is_none_or(|previous| forced && !previous.2)
            {
                requested.insert(id, (actor, reason, forced));
            }
        }
    }
    let (transaction, names) = actor_names(transaction, &requested).await?;
    let found: BTreeMap<Uuid, Cancellation> = requested
        .into_iter()
        .map(|(run_id, (actor, reason, forced))| {
            let name = names.get(&actor).cloned();
            (
                run_id,
                Cancellation {
                    actor,
                    name,
                    reason,
                    forced,
                },
            )
        })
        .collect();
    Ok((transaction, found))
}

async fn actor_names(
    mut transaction: ControlTransaction,
    requested: &BTreeMap<Uuid, (String, String, bool)>,
) -> Result<(ControlTransaction, BTreeMap<String, String>), ControlError> {
    let mut people: BTreeSet<Uuid> = BTreeSet::new();
    for (actor, _, _) in requested.values() {
        if let Some(principal) = actor.strip_prefix("principal:") {
            people.insert(principal.parse().map_err(|error: uuid::Error| {
                ControlError::Invalid(format!("cancel actor {actor} is not a principal: {error}"))
            })?);
        }
    }
    let people: Vec<Uuid> = people.into_iter().collect();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for chunk in people.chunks(NODES_PER_STATEMENT) {
        let rows;
        (transaction, rows) = query(
            transaction,
            &format!(
                "SELECT principal_id, name FROM {{prefix}}principals WHERE principal_id IN ({})",
                Parameter::placeholders(1..=chunk.len())
            ),
            chunk.iter().copied().map(Parameter::Id).collect(),
        )
        .await?;
        for row in rows {
            let principal: Uuid = serde_json::from_value(row["principal_id"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            if let Some(name) = row["name"].as_str() {
                names.insert(format!("principal:{principal}"), name.to_owned());
            }
        }
    }
    Ok((transaction, names))
}
