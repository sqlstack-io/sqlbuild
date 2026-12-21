//! A node's whole output as text, both streams in the order printed or one of them, read a batch of segments at a time so a large log never sits in memory; the download is audited.

use futures_util::Stream;
use serde_json::json;

use crate::evidence::main::sensitive_run_read::sensitive_run_read;
use crate::run_output::_helpers::reads::pages::text_after;
use crate::run_output::_helpers::reads::views::view_line_count;
use crate::run_output::models::{OutputDownload, OutputDownloadQuery, OutputStore, OutputView};
use crate::run_output::types::OutputAccess;
use crate::run_output::types::PersonRunRead;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not in this location and target.
pub async fn download_person_output<A: OutputAccess>(
    store: &ControlStore,
    output: &OutputStore,
    (credentials, run, default_role): PersonRunRead<'_>,
    query: &OutputDownloadQuery,
) -> Result<Option<impl Stream<Item = Result<String, ControlError>> + Send + 'static>, ControlError>
where
    crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let view = OutputView {
        run_id: run.2,
        node: Some(query.node.clone()),
        stream: query.stream,
    };
    let Some((_, first)) = sensitive_run_read(
        store,
        credentials,
        (run, default_role, A::view_evidence()),
        (
            (
                "output.download",
                async |transaction, _| {
                    let (transaction, lines) = view_line_count(transaction, &view).await?;
                    let (transaction, first) = text_after((transaction, output), &view, 1).await?;
                    Ok((transaction, (lines, first)))
                },
                |(lines, _): &(i64, Option<(String, i64)>)| json!({"node": query.node, "stream": query.stream, "lines": lines}),
            ),
            None,
        ),
    )
    .await?
    else {
        return Ok(None);
    };
    let download = OutputDownload {
        store: store.clone(),
        output: output.clone(),
        view,
        reader: (credentials.0.clone(), credentials.1),
        run: (run.0, run.1.to_owned(), run.2),
        default_role,
    };
    Ok(Some(futures_util::stream::unfold(
        (download, Some(Ok(first)), None::<i64>),
        async |(download, ready, after)| {
            let batch = match (ready, after) {
                (Some(batch), _) => batch,
                (None, Some(bound)) => download.batch_after::<A>(bound).await,
                (None, None) => return None,
            };
            match batch {
                Ok(Some((text, next))) => Some((Ok(text), (download, None, Some(next)))),
                Ok(None) => None,
                Err(error) => Some((Err(error), (download, None, None))),
            }
        },
    )))
}
