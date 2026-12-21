//! Search a node's output for text, case-insensitively, from a line forwards or backwards; each search needs view.evidence and is audited.

use serde_json::json;

use crate::evidence::main::sensitive_run_read::sensitive_run_read;
use crate::run_output::_helpers::reads::pages::{search_part, search_whole};
use crate::run_output::_helpers::reads::views::{searched_view, view_chunk_count};
use crate::run_output::constants::SEARCH_CHUNKS;
use crate::run_output::models::{
    OutputSearch, OutputSearchQuery, OutputStore, OutputView, SearchDirection, ViewReader,
};
use crate::run_output::types::OutputAccess;
use crate::run_output::types::PersonRunRead;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not in this location and target; output small enough is searched whole, with a count, and a larger one a bounded part at a time.
pub async fn search_person_output<A: OutputAccess>(
    store: &ControlStore,
    output: &OutputStore,
    (credentials, run, default_role): PersonRunRead<'_>,
    query: &OutputSearchQuery,
) -> Result<Option<OutputSearch>, ControlError>
where
    crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let (needle, view): (String, OutputView) =
        searched_view(run.2, (&query.node, query.stream), &query.text)?;
    let (from, direction) = (
        query.from.unwrap_or(1).max(1),
        query.direction.unwrap_or_default(),
    );
    sensitive_run_read(
        store,
        credentials,
        (run, default_role, A::view_evidence()),
        (
            (
                "output.search",
                async |transaction, _| {
                    let (transaction, chunks) = view_chunk_count(transaction, &view).await?;
                    if chunks <= i64::try_from(SEARCH_CHUNKS).unwrap_or(i64::MAX) {
                        let (transaction, mut reader) = ViewReader::open(
                            (transaction, output),
                            &view,
                            (SearchDirection::Forward, 1),
                        )
                        .await?;
                        return search_whole(
                            (transaction, &mut reader),
                            &needle,
                            (from, direction),
                        )
                        .await;
                    }
                    let bound: i64 = match direction {
                        SearchDirection::Forward => from,
                        SearchDirection::Backward => from + 1,
                    };
                    let (transaction, mut reader) =
                        ViewReader::open((transaction, output), &view, (direction, bound)).await?;
                    search_part((transaction, &mut reader), &needle).await
                },
                |_: &OutputSearch| json!({"node": query.node, "stream": query.stream}),
            ),
            None,
        ),
    )
    .await
}
