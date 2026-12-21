//! Count the lines of a node's output that hold text, case-insensitively, a bounded part at a time, so a large output's search can say how many match; each part is authorized and read in one transaction, and a count's parts are audited once per window.

use serde_json::json;

use crate::evidence::constants::REPEATED_READ_AUDIT;
use crate::evidence::main::sensitive_run_read::sensitive_run_read;
use crate::run_output::_helpers::reads::pages::count_part;
use crate::run_output::_helpers::reads::views::searched_view;
use crate::run_output::models::{
    OutputMatches, OutputMatchesQuery, OutputStore, OutputView, SearchDirection, ViewReader,
};
use crate::run_output::types::OutputAccess;
use crate::run_output::types::PersonRunRead;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not in this location and target; counts from `from` on, at most `SEARCH_CHUNKS` chunks, and says where to count on.
pub async fn count_person_output_matches<A: OutputAccess>(
    store: &ControlStore,
    output: &OutputStore,
    (credentials, run, default_role): PersonRunRead<'_>,
    query: &OutputMatchesQuery,
) -> Result<Option<OutputMatches>, ControlError>
where
    crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let (needle, view): (String, OutputView) =
        searched_view(run.2, (&query.node, query.stream), &query.text)?;
    let from: i64 = query.from.unwrap_or(1).max(1);
    sensitive_run_read(
        store,
        credentials,
        (run, default_role, A::view_evidence()),
        (
            (
                "output.count",
                async |transaction, _| {
                    let (transaction, mut reader) = ViewReader::open(
                        (transaction, output),
                        &view,
                        (SearchDirection::Forward, from),
                    )
                    .await?;
                    count_part((transaction, &mut reader), &needle).await
                },
                |_: &OutputMatches| json!({"node": query.node, "stream": query.stream}),
            ),
            Some(REPEATED_READ_AUDIT),
        ),
    )
    .await
}
