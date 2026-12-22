//! History reads are authorized against the same snapshot as the trigger lookup.
use crate::api::main::transport::not_found::not_found;
use crate::api::models::{DefaultRole, ReadQuery, TargetTicksQuery};
use crate::scheduler::main::list_person_target_ticks::list_person_target_ticks;
use crate::scheduler::main::list_person_ticks::list_person_ticks;
use crate::scheduler::main::list_person_trigger_changes::list_person_trigger_changes;
use crate::scheduler::models::PersonTriggerChange;
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_control::scheduler::models::TickRecord;
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/ticks", operation_id = "listPersonTicks",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("trigger_id" = Uuid, Path),
        ("limit" = Option<u32>, Query, description = "Maximum recent ticks; defaults to 100, capped at 1000")),
    responses((status = 200, body = Vec<TickRecord>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody),
        (status = 404, description = "Trigger not found for a person who may view the whole target")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn ticks<A: crate::access::types::AuditAccess>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target, trigger_id)), Query(options)): (
        Path<(Uuid, String, Uuid)>,
        Query<ReadQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Vec<TickRecord>>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    list_person_ticks::<A>(
        &store,
        (&context, principal),
        (
            (location_id, &target),
            (trigger_id, options.limit.unwrap_or(100)),
        ),
        default_role,
    )
    .await?
    .map(Json)
    .ok_or_else(|| not_found("trigger not found"))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/ticks", operation_id = "listPersonTargetTicks",
    params(("location_id" = Uuid, Path), ("target" = String, Path),
        ("since" = chrono::DateTime<chrono::Utc>, Query, description = "Earliest scheduled time"),
        ("limit" = Option<u32>, Query, description = "Maximum ticks per trigger; defaults to 200, capped at 1000")),
    responses((status = 200, body = Vec<TickRecord>, description = "Each current trigger's newest ticks, newest first"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn target_ticks<A: crate::access::types::AuditAccess>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target)), Query(options)): (Path<(Uuid, String)>, Query<TargetTicksQuery>),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Vec<TickRecord>>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    Ok(Json(
        list_person_target_ticks::<A>(
            &store,
            (&context, principal),
            (
                (location_id, &target),
                (options.since, options.limit.unwrap_or(200)),
            ),
            default_role,
        )
        .await?,
    ))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/changes", operation_id = "listPersonTriggerChanges",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("trigger_id" = Uuid, Path),
        ("limit" = Option<u32>, Query, description = "Maximum recent changes; defaults to 100, capped at 1000")),
    responses((status = 200, body = Vec<PersonTriggerChange>, description = "Operator changes, newest first"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody),
        (status = 404, description = "Trigger not found for a person who may view the whole target")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn trigger_changes<A: crate::access::types::AuditAccess>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Extension(default_role), Extension(redact)): (
        Extension<DefaultRole>,
        Extension<crate::api::types::RedactText>,
    ),
    (Path((location_id, target, trigger_id)), Query(options)): (
        Path<(Uuid, String, Uuid)>,
        Query<ReadQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Vec<PersonTriggerChange>>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    list_person_trigger_changes::<A>(
        &store,
        (&context, principal),
        (
            (location_id, &target),
            (trigger_id, options.limit.unwrap_or(100)),
        ),
        (default_role, redact),
    )
    .await?
    .map(Json)
    .ok_or_else(|| not_found("trigger not found"))
}
