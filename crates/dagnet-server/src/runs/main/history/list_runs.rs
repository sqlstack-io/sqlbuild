use crate::runs::_helpers::history::runs_where;
use crate::runs::models::UnreadableRun;
use crate::runs::types::RunsListing;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;
/// Newest first after an optional cursor, optionally only the runs with a row for one node (queueing writes one per selected node), or the queue in claim order with each run's queue state. A row that can't be read is named by a marker rather than left out or failing the listing.
pub async fn list_runs<R: serde::de::DeserializeOwned>(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    listing: &RunsListing,
    fields: &'static str,
) -> Result<(ControlTransaction, (Vec<R>, Vec<UnreadableRun>)), ControlError> {
    let (limit, before, node) = match listing {
        RunsListing::Newest(limit, before) => (*limit, *before, None),
        RunsListing::Selecting(node, limit, before) => (*limit, *before, Some(node.clone())),
        RunsListing::Queue(limit) => (*limit, None, None),
    };
    let mut parameters = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Integer(i64::from(limit.min(1000))),
    ];
    let filter = match (listing, before) {
        (RunsListing::Queue(_), _) => {
            "AND r.status='queued' AND r.worker_instance IS NULL ORDER BY r.priority DESC, r.queued_at, r.run_id".to_owned()
        }
        (_, before) => {
            let selecting = node.map_or(String::new(), |node| {
                parameters.push(Parameter::Text(node));
                format!("AND EXISTS (SELECT 1 FROM {{prefix}}run_nodes n WHERE n.run_id=r.run_id AND n.node_key=${} AND n.kind='node') ", parameters.len())
            });
            let after = before.map_or(String::new(), |(queued_at, run_id)| {
                parameters.extend([Parameter::Time(queued_at), Parameter::Id(run_id)]);
                let (time, id) = (parameters.len() - 1, parameters.len());
                format!("AND (r.queued_at<${time} OR (r.queued_at=${time} AND r.run_id<${id})) ")
            });
            format!("{selecting}{after}ORDER BY r.queued_at DESC, r.run_id DESC")
        }
    };
    runs_where(fields, transaction, &filter, parameters).await
}
