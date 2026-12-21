//! Person sessions read bounded security facts without machine-token or ambient-viewer access.

use axum::extract::{Query, State};
use axum::{Extension, Json};

use crate::access::main::read_security_audit::read_security_audit;
use crate::api::models::ReadAuditQuery;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuthenticatedPerson;
use dagnet_auth::credentials::models::{AuditContext, SecurityAuditEvent};
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/audit", operation_id = "readSecurityAudit",
    params(("after" = Option<i64>, Query, description = "Exclusive storage-order cursor"),
        ("before" = Option<i64>, Query, description = "Exclusive upper cursor; when set, the page is newest first"), ("limit" = Option<u32>, Query)),
    responses((status = 200, body = Vec<SecurityAuditEvent>), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn read<A: crate::access::types::AuditAccess>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Query(options): Query<ReadAuditQuery>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Vec<SecurityAuditEvent>>, ApiError> {
    Ok(Json(
        read_security_audit::<A>(
            &store,
            (&context, principal),
            (
                (options.after.unwrap_or(0), options.before),
                options.limit.unwrap_or(100),
            ),
        )
        .await?,
    ))
}
