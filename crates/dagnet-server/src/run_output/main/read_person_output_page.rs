//! A page of a node's output, or of the whole run's, forwards, backwards or from the end, with similar lines folded on request; each read needs view.evidence and is audited.

use serde_json::json;

use crate::evidence::constants::REPEATED_READ_AUDIT;
use crate::evidence::main::sensitive_run_read::sensitive_run_read;
use crate::run_output::_helpers::reads::pages::{page_neighbours, page_rows, page_start};
use crate::run_output::_helpers::reads::views::view_line_count;
use crate::run_output::constants::{DEFAULT_PAGE_ROWS, MAX_PAGE_ROWS};
use crate::run_output::models::{OutputPage, OutputPageQuery, OutputStore, OutputView, ViewReader};
use crate::run_output::types::OutputAccess;
use crate::run_output::types::PersonRunRead;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not in this location and target; output nobody printed is an empty page.
pub async fn read_person_output_page<A: OutputAccess>(
    store: &ControlStore,
    output: &OutputStore,
    (credentials, run, default_role): PersonRunRead<'_>,
    query: &OutputPageQuery,
) -> Result<Option<OutputPage>, ControlError>
where
    crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let view = OutputView {
        run_id: run.2,
        node: query.node.clone(),
        stream: query.stream,
    };
    let limit: usize = usize::try_from(
        query
            .limit
            .unwrap_or(DEFAULT_PAGE_ROWS)
            .clamp(1, MAX_PAGE_ROWS),
    )
    .unwrap_or(1);
    let Some(page) = sensitive_run_read(
        store,
        credentials,
        (run, default_role, A::view_evidence()),
        ((
            "output.page",
            async |transaction, _| {
                let (transaction, line_count) = view_line_count(transaction, &view).await?;
                let start = page_start(query, line_count)?;
                let (transaction, mut reader) =
                    ViewReader::open((transaction, output), &view, start).await?;
                let (transaction, page) =
                    page_rows((transaction, &mut reader), limit, (query.collapse, query.around))
                        .await?;
                let (from, to) = (
                    page.low.unwrap_or(start.1),
                    page.high.map_or(start.1, |high| high + 1),
                );
                let (transaction, (next, previous)) =
                    page_neighbours(transaction, &view, (from, to)).await?;
                let page = OutputPage {
                    rows: page.rows,
                    line_count,
                    from,
                    to,
                    next,
                    previous,
                };
                Ok((transaction, page))
            },
            |_: &OutputPage| json!({"node": query.node, "stream": query.stream, "from": query.from, "before": query.before, "tail": query.tail}),
        ), Some(REPEATED_READ_AUDIT)),
    )
    .await?
    else {
        return Ok(None);
    };
    Ok(Some(page))
}
