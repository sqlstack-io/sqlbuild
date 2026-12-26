//! SQLBuild evaluates selections as `sqb build` would, with the planner's index of each publication, and names past runs by their results.

use std::collections::BTreeSet;
use std::sync::Arc;

use dagnet_server::runs::models::SelectionVariables;
use dagnet_server::runs::types::{Evaluated, PastRunsFound, SelectionHost};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;
use uuid::Uuid;

use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::runs::_helpers::lifecycle::publications::cached_publication;
use crate::runs::_helpers::requests::past_runs::{read_past_runs, read_selected_past_runs};
use crate::runs::_helpers::requests::prepared_calls::{evaluate_off_worker, vocabulary_off_worker};
use crate::runs::_helpers::requests::selection_variables::selection_variables;
use crate::runs::constants::AUDIT_KEY_PREFIX;
use crate::runs::main::listings::reads_variable_values::reads_variable_values;
use crate::runs::models::{PastRunResults, PlannerSelection, SelectionVocabulary};
use crate::snapshots::constants::VARIABLES_DOCUMENT;
use crate::snapshots::models::CachedPublication;
use dagnet_server::snapshots::main::read_snapshot_documents::read_snapshot_documents;

impl SelectionHost for PlannerSelection {
    type Publication = CachedPublication;
    /// Tags, folders, jobs, sources, seeds and kinds with their node counts.
    type Vocabulary = SelectionVocabulary;
    type PastRun = PastRunResults;
    const AUDIT_KEY_PREFIX: Option<&'static str> = Some(AUDIT_KEY_PREFIX);
    async fn publication(
        &self,
        transaction: ControlTransaction,
        current: ((Uuid, &str), Uuid),
    ) -> Result<(ControlTransaction, Arc<CachedPublication>), ControlError> {
        cached_publication(transaction, self.0.as_ref(), current).await
    }
    /// The past runs the selectors name are read first; one that can't be read refuses the selection.
    async fn evaluate(
        &self,
        transaction: ControlTransaction,
        (scope, publication): ((Uuid, &str), &CachedPublication),
        (select, exclude): (&str, &str),
    ) -> Result<(ControlTransaction, Evaluated), ControlError> {
        let (transaction, past) = read_selected_past_runs(
            transaction,
            scope,
            (publication.prepared.as_ref(), select, exclude),
        )
        .await?;
        let evaluated = match past {
            Ok(past) => evaluate_off_worker(&publication.prepared, (select, exclude), past).await?,
            Err(problem) => Err(problem),
        };
        Ok((transaction, evaluated))
    }
    async fn vocabulary(
        &self,
        (snapshot_id, publication): (Uuid, &CachedPublication),
    ) -> Result<SelectionVocabulary, ControlError> {
        Ok(SelectionVocabulary {
            snapshot_id: Some(snapshot_id),
            ..vocabulary_off_worker(&publication.prepared).await?
        })
    }
    /// Every variable the project declares, the target or a job sets, or SQL reads; values need view.sql on every current node.
    async fn variables(
        &self,
        transaction: ControlTransaction,
        (principal, (location_id, target), nodes): (Uuid, (Uuid, &str), BTreeSet<String>),
        snapshot_id: Uuid,
    ) -> Result<(ControlTransaction, SelectionVariables), ControlError> {
        let (transaction, documents) =
            read_snapshot_documents(transaction, snapshot_id, Some(&[VARIABLES_DOCUMENT])).await?;
        let (transaction, mut frozen) = frozen_definitions(transaction, [snapshot_id]).await?;
        let definitions = frozen.take(snapshot_id)?;
        let (transaction, values) =
            reads_variable_values(transaction, principal, (location_id, target, nodes)).await?;
        let variables = selection_variables(snapshot_id, &documents, definitions, values)?;
        Ok((transaction, variables))
    }
    async fn past_runs(
        &self,
        transaction: ControlTransaction,
        scope: (Uuid, &str),
        ids: &BTreeSet<String>,
    ) -> Result<(ControlTransaction, PastRunsFound<PastRunResults>), ControlError> {
        read_past_runs(transaction, scope, ids).await
    }
}
