use crate::api::models::ReadResource;
use axum::http::StatusCode;
use dagnet_api::api::errors::ApiError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};
use uuid::Uuid;
/// A guessed resource ID never widens the already authenticated location and target.
pub async fn require_resource(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    (resource, id): (ReadResource, Uuid),
) -> Result<(), ApiError> {
    let (statement, missing) = match resource {
        ReadResource::Run => (
            "SELECT run_id FROM {prefix}runs WHERE run_id=$1 AND location_id=$2 AND target=$3",
            "run not found",
        ),
        ReadResource::Trigger => (
            "SELECT trigger_id FROM {prefix}triggers WHERE trigger_id=$1 AND location_id=$2 AND target=$3",
            "trigger not found",
        ),
    };
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, rows) = query(
        transaction,
        statement,
        vec![
            Parameter::Id(id),
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    commit(transaction).await?;
    if rows.is_empty() {
        return Err(ApiError {
            status: StatusCode::NOT_FOUND,
            message: missing.into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    Ok(())
}
