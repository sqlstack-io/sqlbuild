//! Check reads use live person grants; the list is served from the held copy with its ETag, and SQL and evidence need their own permissions and are audited.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::models::CheckResultPath;
use crate::authorization::models::Action;
use crate::node_states::types::NodeStateCache;
use crate::runs::models::SqlRunHost;
use crate::warehouse_history::main::checks::read_person_check_evidence::read_person_check_evidence;
use crate::warehouse_history::main::checks::read_person_check_sql::read_person_check_sql;
use crate::warehouse_history::models::{CheckEvidence, CheckResult, CheckSql};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_server::api::main::transport::cached_json::cached_json;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::api::models::ReadQuery;
use dagnet_server::node_states::main::list_person_checks::list_person_checks;
use dagnet_server::node_states::main::read_person_check::read_person_check;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/checks", operation_id = "listPersonChecks",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("If-None-Match" = Option<String>, Header, description = "An ETag from an earlier response; 304 while every check's newest result is unchanged")),
    responses((status = 200, body = Vec<CheckResult>, description = "The newest result of every check",
            headers(("ETag" = String, description = "\"<snapshot_id>:<digest of the body>\", or \"<digest>\" before the first publication"))),
        (status = 304, description = "Unchanged since the If-None-Match ETag", headers(("ETag" = String))),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
#[expect(dead_code, reason = "DagNet's person read routes serve it; the annotation keeps SQLBuild's types in the OpenAPI document.")]
pub(crate) async fn list() {}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}", operation_id = "readPersonCheckHistory",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("binding_key" = String, Path),
        ("limit" = Option<u32>, Query, description = "Maximum results, newest first; defaults to 50, capped at 1000")),
    responses((status = 200, body = Vec<CheckResult>, description = "Empty for an unknown check"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
#[expect(dead_code, reason = "DagNet's person read routes serve it; the annotation keeps SQLBuild's types in the OpenAPI document.")]
pub(crate) async fn history() {}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}/sql", operation_id = "readPersonCheckSql",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("binding_key" = String, Path)),
    responses((status = 200, body = Option<CheckSql>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn sql(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Path((location_id, target, binding_key)): Path<(Uuid, String, String)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Option<CheckSql>>, ApiError> {
    Ok(Json(
        read_person_check_sql(
            &store,
            (&context, principal),
            (location_id, &target, &binding_key),
        )
        .await?,
    ))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}/results/{event_id}/evidence", operation_id = "readPersonCheckEvidence",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("binding_key" = String, Path), ("event_id" = Uuid, Path)),
    responses((status = 200, body = Option<CheckEvidence>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
#[expect(dead_code, reason = "DagNet's person read routes serve it; the annotation keeps SQLBuild's types in the OpenAPI document.")]
pub(crate) async fn evidence() {}
