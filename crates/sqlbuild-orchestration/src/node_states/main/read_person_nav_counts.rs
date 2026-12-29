//! The sidebar's counts of a target: checks from the held check list every tab shares, and the rest counted in one read, each with the listing's own authorization.

use uuid::Uuid;

use crate::authorization::models::Action;
use crate::node_states::constants::{FAILING_OUTCOMES, PAUSED_TRIGGER};
use crate::node_states::models::{CheckOutcome, NavCounts, TriggerStatus};
use crate::node_states::types::NodeStateCache;
use crate::runs::models::SqlRunHost;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::listing_read::listing_read;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::main::triggers_in::triggers_in;
use dagnet_server::node_states::main::list_person_checks::list_person_checks;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter};

/// Count what the person may list on `(location_id, target)`, checks first so a refusal is audited once; active runs by the active-runs index's filter.
pub async fn read_person_nav_counts(
    (store, cache): (&ControlStore, &NodeStateCache),
    credentials: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<NavCounts, ControlError> {
    let checks = list_person_checks::<Action, SqlRunHost>(
        cache,
        credentials,
        (location_id, target),
        default_role,
    )
    .await?;
    let failing_checks = tokio::task::spawn_blocking(move || {
        let outcomes: Vec<CheckOutcome> = serde_json::from_slice(&checks.body)
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        Ok::<_, ControlError>(
            outcomes
                .iter()
                .filter(|check| FAILING_OUTCOMES.contains(&check.outcome.as_str()))
                .count() as u64,
        )
    })
    .await??;
    listing_read::<Action, _, _>(
        store,
        (credentials, default_role),
        (location_id, target),
        |transaction, nodes| async move {
            let (transaction, rows) = query(
                transaction,
                "SELECT COUNT(*) AS runs FROM {prefix}runs WHERE location_id=$1 AND target=$2 \
                 AND status IN ('queued', 'launched', 'running', 'unresponsive') AND parent_run_id IS NULL",
                vec![Parameter::Id(location_id), Parameter::Text(target.into())],
            )
            .await?;
            let active_runs = rows.first().and_then(|row| row["runs"].as_u64()).unwrap_or(0);
            let (transaction, triggers) =
                triggers_in::<TriggerStatus>(transaction, (location_id, target)).await?;
            let paused_triggers = triggers
                .iter()
                .filter(|trigger| trigger.status == PAUSED_TRIGGER)
                .count() as u64;
            Ok((
                transaction,
                NavCounts {
                    catalog_nodes: nodes.len() as u64,
                    failing_checks,
                    active_runs,
                    paused_triggers,
                },
            ))
        },
    )
    .await
}
