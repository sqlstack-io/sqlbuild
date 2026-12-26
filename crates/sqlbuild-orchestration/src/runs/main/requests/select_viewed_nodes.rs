//! Resolve a selection to every node it picks in the current publication, for a person who may view it.

use crate::runs::_helpers::requests::prepared_calls::evaluate_off_worker;
use std::collections::BTreeSet;

use uuid::Uuid;

use crate::runs::_helpers::lifecycle::publications::viewed_publication;
use crate::runs::_helpers::requests::past_runs::read_selected_past_runs;
use crate::runs::models::ViewedSelection;
use crate::runs::types::CommandPlanner;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::runs::models::SelectionProblem;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Every key `sqb build --select … --exclude …` picks; an empty selection is every node, even unpublished ones.
pub async fn select_viewed_nodes(
    store: &ControlStore,
    (planner, credentials): (&dyn CommandPlanner, (&AuditContext, Uuid)),
    (location_id, target): (Uuid, &str),
    ((select, exclude), default_role): ((&str, &str), DefaultRole),
) -> Result<ViewedSelection, ControlError> {
    let current = viewed_publication(
        store,
        (planner, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let snapshot_id: Option<Uuid> = current.as_ref().map(|(snapshot, _)| snapshot.snapshot_id);
    if select.trim().is_empty() && exclude.trim().is_empty() {
        return Ok(ViewedSelection {
            snapshot_id,
            keys: None,
            error: None,
        });
    }
    let Some((_, publication)) = current else {
        return Ok(ViewedSelection {
            snapshot_id,
            keys: Some(BTreeSet::new()),
            error: Some(SelectionProblem {
                code: None,
                message: "this target has no publication yet".into(),
                help: None,
                location: None,
                suggestions: Vec::new(),
                refused: None,
            }),
        });
    };
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, past) = read_selected_past_runs(
        transaction,
        (location_id, target),
        (publication.prepared.as_ref(), select, exclude),
    )
    .await?;
    commit(transaction).await?;
    let evaluated = match past {
        Ok(past) => evaluate_off_worker(&publication.prepared, (select, exclude), past).await?,
        Err(problem) => Err(problem),
    };
    Ok(match evaluated {
        Ok(keys) => ViewedSelection {
            snapshot_id,
            keys: Some(keys.into_iter().collect()),
            error: None,
        },
        Err(problem) => ViewedSelection {
            snapshot_id,
            keys: Some(BTreeSet::new()),
            error: Some(*problem),
        },
    })
}
