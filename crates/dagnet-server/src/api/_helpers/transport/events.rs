use crate::api::models::{DefaultRole, PlatformEventsQuery};
use crate::api::types::{ChangeWatch, ServerConfiguration};
use crate::events::main::list_person_platform_events::list_person_platform_events;
use crate::events::models::{PersonPlatformEvent, PersonPlatformEventPage, PlatformEvent};
use axum::extract::{Query, State};
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::AuthenticatedPerson;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/platform/events", operation_id = "listPersonPlatformEvents",
    params(("before" = Option<i64>, Query, description = "Continue after this storage ID of the previous page"),
        ("limit" = Option<u32>, Query, description = "Events to scan; defaults to 200, clamped to 1..500")),
    responses((status = 200, body = ref("#/components/schemas/PersonPlatformEventPage"), content_type = "application/json", description = "One scan of stored platform events newest first, without heartbeats: server-wide ones, and those of targets the person lists"),
        (status = 401, description = "Session rejected")), security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn platform_events<F: ServerConfiguration, W: ChangeWatch>(
    (State(store), Query(options)): (State<ControlStore>, Query<PlatformEventsQuery>),
    Extension(default_role): Extension<DefaultRole>,
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<
    Json<
        PersonPlatformEventPage<
            PersonPlatformEvent<PlatformEvent<F::LocationState, F::RunFailure>>,
        >,
    >,
    ApiError,
> {
    Ok(Json(
        list_person_platform_events::<F::LocationState, F::RunFailure, W>(
            &store,
            principal,
            (options.before, options.limit.unwrap_or(200)),
            default_role,
        )
        .await?,
    ))
}
