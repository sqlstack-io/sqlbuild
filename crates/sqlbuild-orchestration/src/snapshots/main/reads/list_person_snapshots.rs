//! A person browses a target's publications, with their connection settings and warehouses, only with view on every current node, like its jobs.

use crate::authorization::models::Action;
use uuid::Uuid;

use crate::snapshots::_helpers::change_details::changed_definitions;
use crate::snapshots::_helpers::published_listing::{
    job_warehouses, published_changes, published_connections, published_snapshots,
};
use crate::snapshots::constants::{CONNECTION_DOCUMENT, JOBS_DOCUMENT};
use crate::snapshots::models::PublishedSnapshot;
use dagnet_auth::access::main::administrators::person_assigns_roles::person_assigns_roles;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// Newest first, at most 100 publications, with what changed in each changed node; changed roles are named only for people who assign roles.
pub async fn list_person_snapshots(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target), limit): ((Uuid, &str), u32),
    default_role: DefaultRole,
) -> Result<Vec<PublishedSnapshot>, ControlError> {
    let (transaction, _) = authorize_listing::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let scope = vec![
        Parameter::Id(location_id),
        Parameter::Text(target.into()),
        Parameter::Integer(i64::from(limit.min(100))),
    ];
    let (transaction, published) = query(transaction,
        "SELECT snapshot_id, generation, git_revision, CASE WHEN git_dirty THEN 1 ELSE 0 END AS git_dirty, git_author, environment_hash, sqb_version, published_at \
         FROM sqb_snapshots WHERE location_id=$1 AND target=$2 ORDER BY generation DESC LIMIT $3",
        scope.clone()).await?;
    let (transaction, changed) = query(transaction,
        "SELECT c.snapshot_id, c.change_kind, c.subject_key, c.before_hash, c.after_hash FROM sqb_snapshot_changes c \
         WHERE c.snapshot_id IN (SELECT s.snapshot_id FROM sqb_snapshots s WHERE s.location_id=$1 AND s.target=$2 \
           ORDER BY s.generation DESC LIMIT $3) ORDER BY c.snapshot_id, c.change_seq",
        scope.clone()).await?;
    let (transaction, definitions) = changed_definitions(transaction, scope.clone()).await?;
    let body = transaction.hex_column("b.body");
    let (transaction, connected) = query(transaction,
        &format!("SELECT d.snapshot_id, {} AS body FROM sqb_snapshot_documents d JOIN sqb_documents b \
         ON b.document_hash=d.document_hash WHERE d.kind='{CONNECTION_DOCUMENT}' AND d.snapshot_id IN \
         (SELECT s.snapshot_id FROM sqb_snapshots s WHERE s.location_id=$1 AND s.target=$2 \
           ORDER BY s.generation DESC LIMIT $3)", body),
        scope.clone()).await?;
    let newest = "SELECT s.snapshot_id FROM sqb_snapshots s WHERE s.location_id=$1 AND s.target=$2 \
         ORDER BY s.generation DESC LIMIT $3";
    let (transaction, jobs_documents) = query(
        transaction,
        &format!(
            "SELECT d.snapshot_id, d.document_hash FROM sqb_snapshot_documents d \
         WHERE d.kind='{JOBS_DOCUMENT}' AND d.snapshot_id IN ({newest})"
        ),
        scope.clone(),
    )
    .await?;
    let (transaction, jobs_bodies) = query(transaction,
        &format!("SELECT b.document_hash, {body} AS body FROM sqb_documents b WHERE b.document_hash IN \
         (SELECT d.document_hash FROM sqb_snapshot_documents d WHERE d.kind='{JOBS_DOCUMENT}' AND d.snapshot_id IN ({newest}))"),
        scope).await?;
    let (transaction, names_roles) =
        person_assigns_roles::<Action>(transaction, credentials).await?;
    commit(transaction).await?;
    published_snapshots(
        published,
        published_changes(changed, (names_roles, &definitions))?,
        job_warehouses(
            published_connections(connected)?,
            (jobs_documents, jobs_bodies),
        )?,
    )
}
