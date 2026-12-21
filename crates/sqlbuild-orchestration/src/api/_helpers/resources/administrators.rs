//! Reauthenticate membership changes inside the serialized mutation, not only in middleware.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::models::{ServerFacts, ServerRetention, ServerSettings};
use crate::authorization::main::roles::list_role_definitions::list_role_definitions;
use crate::authorization::models::RoleOverview;
use crate::platform::constants::{
    HEARTBEAT_RETENTION_DAYS, LOCATION_RETENTION_DAYS, PLATFORM_ALERT_RETENTION_DAYS,
    SENSOR_EVALUATION_RETENTION_DAYS,
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_auth::credentials::models::AuthenticatedPerson;
use dagnet_server::api::models::LoginMode;
use dagnet_server::health::main::read_installation::read_installation;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/admin/locations/{location_id}/targets/{target}/roles", operation_id = "listRoleDefinitions",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = Vec<RoleOverview>, description = "Built-in roles, then the target's published custom roles"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn definitions(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Path((location_id, target)): Path<(Uuid, String)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Vec<RoleOverview>>, ApiError> {
    Ok(Json(
        list_role_definitions(&store, (&context, principal), (location_id, &target)).await?,
    ))
}

#[utoipa::path(get, path = "/api/admin/server", operation_id = "readServerSettings",
    responses((status = 200, body = ServerSettings), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn server(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Extension(facts), Extension(login_mode)): (Extension<ServerFacts>, Extension<LoginMode>),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<ServerSettings>, ApiError> {
    let installation =
        read_installation::<crate::authorization::models::Action>(&store, (&context, principal))
            .await?;
    Ok(Json(ServerSettings {
        version: facts.version,
        login_mode,
        scheduler: facts.scheduler,
        installation,
        retention: ServerRetention {
            audit_days: i64::from(facts.audit.kept_days()),
            statistics_days: i64::from(facts.statistics.kept_days()),
            snapshots_kept: i64::from(facts.snapshots.kept_count()),
            run_log_days: i64::from(facts.run_logs.days()),
            run_logs_kept: i64::from(facts.run_logs.count()),
            state_history_versions: i64::from(facts.state_history.kept_versions(&store)),
            platform_alert_days: PLATFORM_ALERT_RETENTION_DAYS,
            heartbeat_days: HEARTBEAT_RETENTION_DAYS,
            location_health_days: LOCATION_RETENTION_DAYS,
            sensor_evaluation_days: SENSOR_EVALUATION_RETENTION_DAYS,
        },
    }))
}
