//! A catalog page checks its old-name views against their recorded history, which only the mirror holds whole.

use std::collections::HashSet;

use uuid::Uuid;

use crate::warehouse_metadata::_helpers::ingestion::begin_fenced;
use crate::warehouse_metadata::_helpers::mirror_pages::{
    preview_migrations, preview_old_name_views,
};
use crate::warehouse_metadata::models::{
    CompatibilityViews, CompatibilityViewsRead, WarehouseOldNameRecord,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Whether `step` puts its old-name view in the requested namespace; an unnamed database is the default one.
fn in_namespace(step: &WarehouseOldNameRecord, request: &CompatibilityViewsRead) -> bool {
    let same = |left: Option<&str>, right: Option<&str>| match (left, right) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
        _ => true,
    };
    step.old_schema
        .as_deref()
        .is_some_and(|schema| schema.eq_ignore_ascii_case(&request.location.schema))
        && same(
            step.old_database.as_deref(),
            request.location.database.as_deref(),
        )
}

/// Every mirrored step and move of the old-name views whose old name is in the requested namespace.
pub async fn read_compatibility_views(
    store: &ControlStore,
    scope: (Uuid, &str),
    request: &CompatibilityViewsRead,
) -> Result<CompatibilityViews, ControlError> {
    if request.location.schema.trim().is_empty() {
        return Err(ControlError::Invalid(
            "old-name views are read for one namespace".into(),
        ));
    }
    let transaction = begin_fenced(
        store,
        scope,
        (request.session_id, request.generation),
        TransactionMode::Read,
    )
    .await?;
    let (transaction, steps) = preview_old_name_views(transaction, scope).await?;
    let moves: HashSet<String> = steps
        .iter()
        .filter(|step| in_namespace(step, request))
        .map(|step| step.migration_event_id.clone())
        .collect();
    if moves.is_empty() {
        commit(transaction).await?;
        return Ok(CompatibilityViews::default());
    }
    let (transaction, migrations) = preview_migrations(transaction, scope).await?;
    commit(transaction).await?;
    Ok(CompatibilityViews {
        migrations: migrations
            .into_iter()
            .filter(|migration| moves.contains(&migration.event_id))
            .collect(),
        old_name_views: steps
            .into_iter()
            .filter(|step| moves.contains(&step.migration_event_id))
            .collect(),
    })
}
