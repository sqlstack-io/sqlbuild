//! A plan preview plans from the mirror; a location holding the current mirror version reads no records.

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::begin_fenced;
use crate::warehouse_metadata::_helpers::mirror_pages::{
    preview_consumption, preview_fingerprints, preview_latest_runs, preview_migrations,
    preview_observations, preview_old_name_views, preview_relations, preview_synced_at,
    preview_version,
};
use crate::warehouse_metadata::models::{PreviewCopy, PreviewCopyRead};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

pub async fn read_preview_copy(
    store: &ControlStore,
    scope: (Uuid, &str),
    request: &PreviewCopyRead,
) -> Result<PreviewCopy, ControlError> {
    let transaction = begin_fenced(
        store,
        scope,
        (request.session_id, request.generation),
        TransactionMode::Read,
    )
    .await?;
    let (transaction, version) = preview_version(transaction, scope).await?;
    if request.known_version.as_ref() == Some(&version) {
        commit(transaction).await?;
        return Ok(PreviewCopy {
            synced_at: None,
            relations: Vec::new(),
            fingerprints: Vec::new(),
            latest_runs: Vec::new(),
            observations: Vec::new(),
            consumption: Vec::new(),
            migrations: None,
            old_name_views: None,
            version,
            unchanged: true,
        });
    }
    let (transaction, relations) = preview_relations(transaction, scope).await?;
    let (transaction, fingerprints) = preview_fingerprints(transaction, scope).await?;
    let (transaction, latest_runs) = preview_latest_runs(transaction, scope).await?;
    let (transaction, observations) = preview_observations(transaction, scope).await?;
    let (transaction, consumption) = if request.consumption {
        preview_consumption(transaction, scope).await?
    } else {
        (transaction, Vec::new())
    };
    let (transaction, migrations, old_name_views) = if request.migrations {
        let (transaction, migrations) = preview_migrations(transaction, scope).await?;
        let (transaction, views) = preview_old_name_views(transaction, scope).await?;
        (transaction, Some(migrations), Some(views))
    } else {
        (transaction, None, None)
    };
    let (transaction, synced_at) = preview_synced_at(transaction, scope).await?;
    commit(transaction).await?;
    Ok(PreviewCopy {
        synced_at,
        relations,
        fingerprints,
        latest_runs,
        observations,
        consumption,
        migrations,
        old_name_views,
        version,
        unchanged: false,
    })
}
