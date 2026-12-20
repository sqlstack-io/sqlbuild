//! A person plans a build command on the location; the plan never becomes a run.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use uuid::Uuid;

use crate::plan_reads::models::{
    PlanDiffQuery, PlanDiffRead, PlanRows, PlanRowsQuery, PlanSummaryRead,
};
use crate::platform::main::person_reads::read_person_plan::read_person_plan;
use crate::platform::main::person_reads::read_person_plan_diff::read_person_plan_diff;
use crate::platform::main::person_reads::read_person_plan_rows::read_person_plan_rows;
use crate::platform::main::person_reads::read_person_plan_summary::read_person_plan_summary;
use crate::platform::models::LocationWorkRecord;
use crate::runs::main::requests::cancel_person_plan::cancel_person_plan;
use crate::runs::main::requests::leave_person_plan::leave_person_plan;
use crate::runs::main::requests::request_person_plan::request_person_plan;
use crate::runs::models::{PlanAccepted, PlanRequest};
use crate::runs::types::CommandPlanner;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_store::store::models::ControlStore;

#[utoipa::path(post, path = "/api/control/locations/{location_id}/targets/{target}/plans",
    operation_id = "requestPlan",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("x-sqb-csrf" = String, Header)),
    request_body = PlanRequest,
    responses((status = 200, body = PlanAccepted, description = "The plan to read: a new one, or the person's unfinished plan of the same command"), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn request(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Path((location_id, target)): Path<(Uuid, String)>,
    (Extension(AuthenticatedPerson(principal, _)), Extension(planner)): (
        Extension<AuthenticatedPerson>,
        Extension<Arc<dyn CommandPlanner>>,
    ),
    Json(request): Json<PlanRequest>,
) -> Result<Json<PlanAccepted>, ApiError> {
    Ok(Json(
        request_person_plan(
            &store,
            (&context, principal, planner.as_ref()),
            (location_id, &target, &request),
        )
        .await?,
    ))
}

#[utoipa::path(post, path = "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/leave",
    operation_id = "leavePlan",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("request_id" = Uuid, Path), ("x-sqb-csrf" = String, Header)),
    responses((status = 204, description = "Noted: the unfinished plan is cancelled unless it is read again within 30 seconds; nothing happens for a finished plan or anyone else's"),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn leave(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Path((location_id, target, request_id)): Path<(Uuid, String, Uuid)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<StatusCode, ApiError> {
    leave_person_plan(
        &store,
        (&context, principal),
        (location_id, &target, request_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/cancel",
    operation_id = "cancelPlan",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("request_id" = Uuid, Path), ("x-sqb-csrf" = String, Header)),
    responses((status = 204, description = "The unfinished plan is cancelled: a waiting plan never runs and a running one stops at its next step; nothing happens for a finished plan or anyone else's"),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn cancel(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Path((location_id, target, request_id)): Path<(Uuid, String, Uuid)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<StatusCode, ApiError> {
    cancel_person_plan(
        &store,
        (&context, principal),
        (location_id, &target, request_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}",
    operation_id = "readPlan",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("request_id" = Uuid, Path)),
    responses((status = 200, body = Option<LocationWorkRecord>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn read(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Path((location_id, target, request_id)): Path<(Uuid, String, Uuid)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Option<LocationWorkRecord>>, ApiError> {
    Ok(Json(
        read_person_plan(
            &store,
            (&context, principal),
            (location_id, &target, request_id),
        )
        .await?,
    ))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/summary",
    operation_id = "readPlanSummary",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("request_id" = Uuid, Path)),
    responses((status = 200, body = Option<PlanSummaryRead>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn summary(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Path((location_id, target, request_id)): Path<(Uuid, String, Uuid)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Option<PlanSummaryRead>>, ApiError> {
    Ok(Json(
        read_person_plan_summary(
            &store,
            (&context, principal),
            (location_id, &target, request_id),
        )
        .await?,
    ))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/rows",
    operation_id = "readPlanRows",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("request_id" = Uuid, Path),
        ("section" = inline(crate::plan_reads::models::PlanRowSection), Query, description = "The section to page"),
        ("offset" = Option<usize>, Query, description = "Rows to skip; 0 by default"),
        ("limit" = Option<usize>, Query, description = "At most this many rows, capped at 1000"),
        ("name" = Option<String>, Query, description = "Only rows whose name contains this, ignoring case"),
        ("member" = Option<String>, Query, description = "The member whose plan to page; required for a group's plan, refused for any other")),
    responses((status = 200, body = Option<PlanRows>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn rows(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Path((location_id, target, request_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<PlanRowsQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Option<PlanRows>>, ApiError> {
    Ok(Json(
        read_person_plan_rows(
            &store,
            (&context, principal),
            (location_id, &target, request_id),
            query,
        )
        .await?,
    ))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/diff",
    operation_id = "readPlanDiff",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("request_id" = Uuid, Path),
        ("model" = String, Query, description = "The planned model whose diff to read"),
        ("member" = Option<String>, Query, description = "The member the model was planned in; required for a group's plan, refused for any other")),
    responses((status = 200, body = PlanDiffRead), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody),
        (status = 404, description = "No diff of that model, or no view.sql on every current node")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn diff(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Path((location_id, target, request_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<PlanDiffQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<PlanDiffRead>, ApiError> {
    read_person_plan_diff(
        &store,
        (&context, principal),
        (
            (location_id, &target, request_id),
            (query.member.as_deref(), &query.model),
        ),
    )
    .await?
    .map(Json)
    .ok_or_else(|| ApiError {
        status: axum::http::StatusCode::NOT_FOUND,
        message: "plan diff not found".into(),
        decision_id: None,
        code: None,
        field: None,
        cause: None,
    })
}
