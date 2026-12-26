//! Maintenance history, lost-run blocks and microbatch coverage reads use live person grants over the whole target.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::models::{LostRunBlock, ServerFacts};
use crate::warehouse_history::main::maintenance::read_person_maintenance::read_person_maintenance;
use crate::warehouse_history::main::maintenance::read_person_microbatch_coverage::read_person_microbatch_coverage;
use crate::warehouse_history::models::{
    CoverageQuery, MaintenanceHistory, MaintenanceQuery, MicrobatchCoverage,
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_server::api::models::DefaultRole;
use dagnet_server::lost_runs::main::read_person_target_lost_run_blocks::read_person_target_lost_run_blocks;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/maintenance", operation_id = "readPersonMaintenance",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("node" = Option<String>, Query, description = "Only moves into this model, and no janitor events"),
        ("limit" = Option<u32>, Query, description = "Maximum moves and janitor events each; defaults to 100, capped at 1000")),
    responses((status = 200, body = MaintenanceHistory), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn read(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target)), Query(options)): (Path<(Uuid, String)>, Query<MaintenanceQuery>),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<MaintenanceHistory>, ApiError> {
    Ok(Json(
        read_person_maintenance(
            &store,
            (&context, principal),
            (location_id, &target, &options),
            default_role,
        )
        .await?,
    ))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/lost-run-blocks", operation_id = "listPersonLostRunBlocks",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = Vec<LostRunBlock>, description = "Every lost run still blocking nodes on the target, the oldest loss first"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn lost_run_blocks(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Extension(default_role), Extension(facts)): (Extension<DefaultRole>, Extension<ServerFacts>),
    Path((location_id, target)): Path<(Uuid, String)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Vec<LostRunBlock>>, ApiError> {
    Ok(Json(
        read_person_target_lost_run_blocks::<Action, SqlRunHost>(
            &store,
            (&context, principal),
            (location_id, &target),
            (default_role, facts.stale_claim_timeout),
        )
        .await?
        .into_iter()
        .map(LostRunBlock::from)
        .collect(),
    ))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/microbatches/{model}", operation_id = "readPersonMicrobatchCoverage",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("model" = String, Path),
        ("limit" = Option<u32>, Query, description = "Maximum newest batches; defaults to 200, capped at 1000")),
    responses((status = 200, body = Option<MicrobatchCoverage>, description = "Null when the model has no tracked coverage"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn coverage(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target, model)), Query(options)): (
        Path<(Uuid, String, String)>,
        Query<CoverageQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Option<MicrobatchCoverage>>, ApiError> {
    Ok(Json(
        read_person_microbatch_coverage(
            &store,
            (&context, principal),
            ((location_id, &target), (&model, &options)),
            default_role,
        )
        .await?,
    ))
}
