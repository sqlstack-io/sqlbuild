//! Person sessions only. An unresolved sensor choice rejects the entire batch.
use crate::api::models::{TriggerBatchResponse, TriggerChoiceNeededBody};
use crate::scheduler::main::change_person_trigger::change_person_trigger;
use crate::scheduler::main::change_person_triggers::change_person_triggers;
use crate::scheduler::models::{TriggerBatchOutcome, TriggerChangeBatch, TriggerChangeRequest};
use crate::scheduler::types::TriggerOperator;
use axum::{Extension, Json, extract::State};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::MutationResponse;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_store::store::models::ControlStore;
#[utoipa::path(post, path = "/api/control/triggers", operation_id = "changeTrigger",
    params(("x-csrf" = String, Header)), request_body = TriggerChangeRequest,
    responses((status = 200, body = MutationResponse), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn change_trigger<A: TriggerOperator>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    Json(request): Json<TriggerChangeRequest>,
) -> Result<Json<MutationResponse>, ApiError> {
    Ok(Json(MutationResponse {
        applied: change_person_trigger::<A>(&store, (&context, principal), &request).await?,
    }))
}

#[utoipa::path(post, path = "/api/control/triggers/batch", operation_id = "changeTriggers",
    params(("x-csrf" = String, Header)), request_body = TriggerChangeBatch,
    responses((status = 200, body = TriggerBatchResponse), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody),
        (status = 409, body = TriggerChoiceNeededBody, description = "Some sensors need a choice of catching up or skipping; nothing changed")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn change_triggers<A: TriggerOperator>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
    Json(batch): Json<TriggerChangeBatch>,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;
    Ok(
        match change_person_triggers::<A>(&store, (&context, principal), &batch.changes).await? {
            TriggerBatchOutcome::Applied(applied) => {
                Json(TriggerBatchResponse { applied }).into_response()
            }
            TriggerBatchOutcome::ChoiceNeeded(sensors) => (
                axum::http::StatusCode::CONFLICT,
                Json(TriggerChoiceNeededBody {
                    error: format!(
                        "{} paused {} would turn on with missed events and no choice of catching up or skipping; nothing changed",
                        sensors.len(),
                        if sensors.len() == 1 { "sensor" } else { "sensors" }
                    ),
                    sensors,
                }),
            )
                .into_response(),
        },
    )
}
