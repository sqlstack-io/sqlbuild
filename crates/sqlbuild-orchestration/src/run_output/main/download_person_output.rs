//! A node's whole output as text, both streams in the order printed or one of them, read a batch of segments at a time so a large log never sits in memory; the download is audited.

use futures_util::Stream;
use serde_json::json;

use uuid::Uuid;

use crate::credentials::models::{Action, AuditContext, DefaultRole};
use crate::run_output::_helpers::reads::pages::text_after;
use crate::run_output::_helpers::reads::views::view_line_count;
use crate::run_output::models::{OutputDownloadQuery, OutputStore, OutputView};
use crate::run_output::types::PersonRunRead;
use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
use crate::warehouse_history::main::runs::read_more_run_evidence::read_more_run_evidence;
use crate::warehouse_history::main::runs::read_run_evidence::read_run_evidence;

/// `None` when the run is not in this location and target.
pub async fn download_person_output(
    store: &ControlStore,
    output: &OutputStore,
    (credentials, run, default_role): PersonRunRead<'_>,
    query: &OutputDownloadQuery,
) -> Result<Option<impl Stream<Item = Result<String, ControlError>> + Send + 'static>, ControlError>
{
    let view = OutputView {
        run_id: run.2,
        node: Some(query.node.clone()),
        stream: query.stream,
    };
    // The first batch is read in the transaction that authorized and audited the download; each
    // later batch in a transaction that authorizes it again.
    let Some((_, first)) = read_run_evidence(
        store,
        credentials,
        (run, default_role, Action::ViewEvidence),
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
    let download = Download {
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
                (None, Some(bound)) => download.batch_after(bound).await,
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

/// What a download needs to read its later batches, owned so the stream outlives the request.
struct Download {
    store: ControlStore,
    output: OutputStore,
    view: OutputView,
    reader: (AuditContext, Uuid),
    run: (Uuid, String, Uuid),
    default_role: DefaultRole,
}

impl Download {
    /// The batch from `bound` on, authorized again in the transaction that reads it; a run gone
    /// since the download began ends it with an error rather than a short file.
    async fn batch_after(&self, bound: i64) -> Result<Option<(String, i64)>, ControlError> {
        let (location_id, target, run_id) = (self.run.0, self.run.1.as_str(), self.run.2);
        read_more_run_evidence(
            &self.store,
            (&self.reader.0, self.reader.1),
            (
                (location_id, target, run_id),
                self.default_role,
                Action::ViewEvidence,
            ),
            async |transaction| text_after((transaction, &self.output), &self.view, bound).await,
        )
        .await?
        .ok_or_else(|| {
            ControlError::Invalid(format!(
                "run {run_id} was removed while its output downloaded"
            ))
        })
    }
}
