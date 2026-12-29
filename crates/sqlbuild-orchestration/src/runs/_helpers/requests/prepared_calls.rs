//! Plan, evaluate, locate refusals and list selectors over a prepared publication on a blocking thread, where its selector graphs are built and searched.

use std::sync::Arc;

use crate::runs::models::{CommandLocation, CommandPlan, SelectionVocabulary};
use crate::runs::types::{PastRuns, PreparedPublication};
use dagnet_server::runs::models::SelectionProblem;
use dagnet_store::store::errors::ControlError;

/// `call` on the prepared publication, off the async snapshot_files.
pub(in crate::runs) async fn off_worker<T: Send + 'static>(
    prepared: &Arc<dyn PreparedPublication>,
    call: impl FnOnce(&dyn PreparedPublication) -> T + Send + 'static,
) -> Result<T, ControlError> {
    let prepared = Arc::clone(prepared);
    Ok(tokio::task::spawn_blocking(move || call(prepared.as_ref())).await?)
}

/// [`PreparedPublication::plan`] off the async snapshot_files.
pub(in crate::runs) async fn plan_off_worker(
    prepared: &Arc<dyn PreparedPublication>,
    command: &[String],
    past: PastRuns,
) -> Result<Result<CommandPlan, String>, ControlError> {
    let command = command.to_vec();
    off_worker(prepared, move |prepared| prepared.plan(&command, &past)).await
}

/// [`PreparedPublication::refused_word`] off the async snapshot_files.
pub(in crate::runs) async fn refused_word_off_worker(
    prepared: &Arc<dyn PreparedPublication>,
    command: &[String],
    past: PastRuns,
    refusal: &str,
) -> Result<Option<CommandLocation>, ControlError> {
    let (command, refusal) = (command.to_vec(), refusal.to_owned());
    off_worker(prepared, move |prepared| {
        prepared.refused_word(&command, &past, &refusal)
    })
    .await
}

/// [`PreparedPublication::evaluate`] off the async snapshot_files.
pub(in crate::runs) async fn evaluate_off_worker(
    prepared: &Arc<dyn PreparedPublication>,
    (select, exclude): (&str, &str),
    past: PastRuns,
) -> Result<Result<Vec<String>, Box<SelectionProblem>>, ControlError> {
    let (prepared, select, exclude) = (Arc::clone(prepared), select.to_owned(), exclude.to_owned());
    Ok(tokio::task::spawn_blocking(move || prepared.evaluate((&select, &exclude), &past)).await?)
}

/// [`PreparedPublication::vocabulary`] off the async snapshot_files.
pub(in crate::runs) async fn vocabulary_off_worker(
    prepared: &Arc<dyn PreparedPublication>,
) -> Result<SelectionVocabulary, ControlError> {
    let prepared = Arc::clone(prepared);
    Ok(tokio::task::spawn_blocking(move || prepared.vocabulary()).await?)
}
