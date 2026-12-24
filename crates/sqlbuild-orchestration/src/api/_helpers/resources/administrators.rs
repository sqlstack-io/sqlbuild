//! Project role definitions and the host-specific retention settings.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::models::ServerFacts;
use crate::authorization::main::roles::list_role_definitions::list_role_definitions;
use crate::authorization::types::RoleOverview;
use crate::platform::constants::{HEARTBEAT_RETENTION_DAYS, PLATFORM_ALERT_RETENTION_DAYS};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_auth::credentials::models::AuthenticatedPerson;
use dagnet_server::api::models::LoginMode;
use dagnet_server::api::models::{ServerRetention, ServerSettings};
use dagnet_server::health::models::InstallationRecord;
use dagnet_server::platform::constants::{
    LOCATION_RETENTION_DAYS, SENSOR_EVALUATION_RETENTION_DAYS,
};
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

impl dagnet_server::api::types::ServerConfiguration for ServerFacts {
    type LocationState = crate::platform::models::LocationState;
    type RunFailure = crate::platform::models::RunFailureEvent;
    type PersonAccess = crate::authorization::models::PersonAccess;
    async fn bootstrap(
        self,
        store: &ControlStore,
        principal: Uuid,
        default_role: dagnet_server::api::models::DefaultRole,
    ) -> Result<(String, Option<Self::PersonAccess>), dagnet_store::store::errors::ControlError>
    {
        let access = crate::authorization::main::people::read_person_access::read_person_access(
            store,
            principal,
            default_role,
        )
        .await?;
        Ok((self.version, access))
    }
    fn settings(
        self,
        store: &ControlStore,
        login_mode: LoginMode,
        installation: InstallationRecord,
    ) -> ServerSettings {
        ServerSettings {
            version: self.version,
            login_mode,
            scheduler: self.scheduler,
            installation,
            retention: ServerRetention {
                audit_days: Some(i64::from(self.audit.kept_days())),
                statistics_days: Some(i64::from(self.statistics.kept_days())),
                snapshots_kept: Some(i64::from(self.snapshots.kept_count())),
                run_log_days: Some(i64::from(self.run_logs.days())),
                run_logs_kept: Some(i64::from(self.run_logs.count())),
                state_history_versions: Some(i64::from(self.state_history.kept_versions(store))),
                platform_alert_days: Some(PLATFORM_ALERT_RETENTION_DAYS),
                heartbeat_days: Some(HEARTBEAT_RETENTION_DAYS),
                location_health_days: Some(LOCATION_RETENTION_DAYS),
                sensor_evaluation_days: Some(SENSOR_EVALUATION_RETENTION_DAYS),
                run_summary_days: None,
                scheduler_event_days: None,
            },
        }
    }
}
