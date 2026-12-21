//! One job's declaration needs the same view as the job list: every current node of the target; its variables' values, and its source that shows them, need view.sql there too.

use uuid::Uuid;

use crate::declarations::_helpers::documents::decode_declarations;
use crate::declarations::_helpers::job_detail::{
    cursor_type, declared_job, declared_settings, snapshot_relations,
};
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::declarations::main::jobs::published_job::published_job;
use crate::declarations::models::JobDetailRecord;
use crate::runs::main::listings::reads_variable_values::reads_variable_values;
use crate::snapshots::constants::DECLARATIONS_DOCUMENT;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listed_nodes::authorize_listed_nodes;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::declarations::models::ServerPoolCaps;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// `None` when the target publishes no job by that name; refusal comes first either way.
pub async fn read_person_job(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    (location_id, target, job_key): (Uuid, &str, &str),
    (default_role, caps): (DefaultRole, &ServerPoolCaps),
) -> Result<Option<JobDetailRecord>, ControlError> {
    let (transaction, _, current) = authorize_listed_nodes::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, published) =
        published_job(transaction, (location_id, target, job_key)).await?;
    let Some(snapshot_id) = published.map(|job| job.snapshot_id) else {
        commit(transaction).await?;
        return Ok(None);
    };
    let (transaction, mut frozen) = frozen_definitions(transaction, [snapshot_id]).await?;
    let definitions = frozen.take(snapshot_id)?;
    let (kind, job, members) = declared_job(&definitions, job_key)?;
    let (member_of, pools, concurrency) =
        snapshot_relations(&definitions, (job_key, &job), (caps, (location_id, target)));
    let (transaction, values) =
        reads_variable_values(transaction, credentials, (location_id, target, current)).await?;
    let (settings, variables, ignore_audit_failures) = declared_settings(&job, values);
    let (transaction, nodes) =
        read_snapshot_nodes(transaction, snapshot_id, &job.selection).await?;
    let (transaction, documents) =
        read_snapshot_documents(transaction, snapshot_id, Some(&[DECLARATIONS_DOCUMENT])).await?;
    commit(transaction).await?;
    let declaration = match values {
        true => decode_declarations(&documents)?.jobs.remove(job_key),
        false => None,
    };
    Ok(Some(JobDetailRecord {
        job_key: job_key.into(),
        kind,
        description: job.description,
        snapshot_id,
        settings,
        variables,
        members,
        member_of,
        cursor_type: cursor_type(&nodes),
        selection: job.selection,
        pools,
        concurrency,
        ignore_audit_failures,
        resolved_concurrency: job.resolved_concurrency,
        select: job.select,
        exclude: job.exclude,
        targets: job.targets,
        declared_at: job.declared_at,
        declaration,
        owner: job.owner,
        overlap: job.overlap,
        work: job.work.run_work(),
        on_failure: job.on_failure,
    }))
}
