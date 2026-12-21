//! A person reads the providers of the current snapshot with view on every current node, like jobs.

use serde::Deserialize;
use uuid::Uuid;

use crate::declarations::_helpers::job_detail::Caps;
use crate::declarations::_helpers::reads::{jobs_in, with_provider_jobs};
use crate::declarations::models::{ProviderRecord, ProvidersRead};
use crate::snapshots::main::reads::read_current_record::read_current_record;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn read_person_providers(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<ProvidersRead, ControlError> {
    let (transaction, _) = authorize_listing::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        credentials,
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let Some(snapshot) = snapshot else {
        commit(transaction).await?;
        return Ok(ProvidersRead {
            snapshot_id: None,
            providers: Vec::new(),
        });
    };
    let (transaction, documents) =
        read_snapshot_documents(transaction, snapshot.snapshot_id, Some(&["providers"])).await?;
    let (transaction, jobs) = jobs_in(transaction, (location_id, target), &Caps::new()).await?;
    commit(transaction).await?;
    let providers: Vec<ProviderRecord> = match documents.get("providers") {
        Some(document) => Vec::<ProviderRecord>::deserialize(&document["providers"])
            .map_err(|error| ControlError::Invalid(format!("providers document: {error}")))?,
        None => Vec::new(),
    };
    Ok(ProvidersRead {
        snapshot_id: Some(snapshot.snapshot_id),
        providers: providers
            .into_iter()
            .map(|provider| with_provider_jobs(provider, &jobs))
            .collect(),
    })
}
