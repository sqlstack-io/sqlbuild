//! Acknowledgements and dismissals belong to the authenticated person's target.
use crate::acknowledgements::main::acknowledge_person_attention::acknowledge_person_attention;
use crate::acknowledgements::main::acknowledge_person_run::acknowledge_person_run;
use crate::acknowledgements::main::dismiss_person_skipped_event::dismiss_person_skipped_event;
use crate::acknowledgements::main::list_person_acknowledgements::list_person_acknowledgements;
use crate::acknowledgements::main::list_person_attention_acknowledgements::list_person_attention_acknowledgements;
use crate::acknowledgements::models::AttentionSnooze;
use crate::acknowledgements::models::{
    AcknowledgementRequest, AttentionAcknowledgementRequest, AttentionAcknowledgements,
    RunAcknowledgement, SkippedEventDismissalRequest,
};
use crate::acknowledgements::types::AcknowledgementHost;
use crate::api::models::DefaultRole;
use axum::{
    Extension, Json,
    extract::{Path, State},
};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::MutationResponse;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_store::store::models::ControlStore;
use uuid::Uuid;
#[utoipa::path(post, path = "/api/control/locations/{location_id}/targets/{target}/acknowledgements", operation_id = "acknowledgeRun",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("x-csrf" = String, Header)),
    request_body = AcknowledgementRequest,
    responses((status = 200, body = MutationResponse, description = "Whether the run's acknowledgement changed"),
        (status = 400, description = "The run is not in this location and target, or the event ID was reused"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn acknowledge<A: AcknowledgementHost>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Path((location_id, target)), Extension(default_role)): (
        Path<(Uuid, String)>,
        Extension<DefaultRole>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    Json(request): Json<AcknowledgementRequest>,
) -> Result<Json<MutationResponse>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    Ok(Json(MutationResponse {
        applied: acknowledge_person_run::<A>(
            &store,
            (&context, principal),
            (location_id, &target, &request),
            default_role,
        )
        .await?,
    }))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/acknowledgements", operation_id = "listRunAcknowledgements",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = Vec<RunAcknowledgement>, description = "Runs marked handled in the last week"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn acknowledgements<A: AcknowledgementHost>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(default_role): Extension<DefaultRole>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<Vec<RunAcknowledgement>>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    Ok(Json(
        list_person_acknowledgements::<A>(
            &store,
            (&context, principal),
            (location_id, &target),
            default_role,
        )
        .await?,
    ))
}

#[utoipa::path(post, path = "/api/control/locations/{location_id}/targets/{target}/attention-acknowledgements", operation_id = "acknowledgeAttention",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("x-csrf" = String, Header)),
    request_body = AttentionAcknowledgementRequest,
    responses((status = 200, body = MutationResponse, description = "Whether the condition's acknowledgement changed"),
        (status = 400, description = "The key, shape or reason is invalid, or the event ID was reused"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn acknowledge_attention<A: AcknowledgementHost>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Path((location_id, target)), Extension(default_role), Extension(snooze)): (
        Path<(Uuid, String)>,
        Extension<DefaultRole>,
        Extension<AttentionSnooze>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    Json(request): Json<AttentionAcknowledgementRequest>,
) -> Result<Json<MutationResponse>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    Ok(Json(MutationResponse {
        applied: acknowledge_person_attention::<A>(
            &store,
            (&context, principal),
            (location_id, &target, &request),
            (default_role, snooze),
        )
        .await?,
    }))
}

#[utoipa::path(post, path = "/api/control/locations/{location_id}/targets/{target}/skipped-event-dismissals", operation_id = "dismissSkippedEvent",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("x-csrf" = String, Header)),
    request_body = SkippedEventDismissalRequest,
    responses((status = 200, body = MutationResponse, description = "Whether the skipped stored event's problem was dismissed now; it stays in the history"),
        (status = 400, description = "No such skipped event, one of another target, or the event ID was reused"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn dismiss_skipped_event<A: AcknowledgementHost>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Path((location_id, target)), Extension(default_role)): (
        Path<(Uuid, String)>,
        Extension<DefaultRole>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    Json(request): Json<SkippedEventDismissalRequest>,
) -> Result<Json<MutationResponse>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    Ok(Json(MutationResponse {
        applied: dismiss_person_skipped_event::<A>(
            &store,
            (&context, principal),
            (location_id, &target, &request),
            default_role,
        )
        .await?,
    }))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/attention-acknowledgements", operation_id = "listAttentionAcknowledgements",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = AttentionAcknowledgements, description = "Conditions marked handled within two snoozes, lapsed ones included, and the snooze"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn attention_acknowledgements<A: AcknowledgementHost>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    (Extension(default_role), Extension(snooze)): (
        Extension<DefaultRole>,
        Extension<AttentionSnooze>,
    ),
    Path((location_id, target)): Path<(Uuid, String)>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<AttentionAcknowledgements>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    Ok(Json(
        list_person_attention_acknowledgements::<A>(
            &store,
            (&context, principal),
            (location_id, &target),
            (default_role, snooze),
        )
        .await?,
    ))
}
