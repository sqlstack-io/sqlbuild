//! A run's page follows each of its runs with one read: events, statements and, when asked, output, each on from its own cursor.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::models::{RunFollowQuery, RunFollowRecord, ServerFacts};
use crate::warehouse_history::main::runs::read_person_run_statements::read_person_run_statements;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_server::api::main::transport::event_types::event_types;
use dagnet_server::api::main::transport::not_found::not_found;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::api::models::RequestId;
use dagnet_server::run_output::main::follow_person_output::follow_person_output;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/follow", operation_id = "followPersonRun",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path), RunFollowQuery),
    responses((status = 200, body = RunFollowRecord, description = "The run's events and statements since the cursors given, and its output when asked; each part is authorized and audited as its own read is"),
        (status = 401, description = "Session rejected"), (status = 403, body = dagnet_api::api::models::ApiErrorBody),
        (status = 404, description = "Run not found for a person who may view the whole target")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn follow_run(
    (State(store), Extension(context), Extension(facts)): (
        State<ControlStore>,
        Extension<AuditContext>,
        Extension<ServerFacts>,
    ),
    (Extension(default_role), Extension(RequestId(request))): (
        Extension<DefaultRole>,
        Extension<RequestId>,
    ),
    (Path((location_id, target, run_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<RunFollowQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<RunFollowRecord>, ApiError> {
    let person = (&context, principal);
    let run = (location_id, target.as_str(), run_id);
    let types = event_types(&query.event_types);
    let missing = || not_found("run not found");
    let events = read_person_run_events::<Action, SqlRunHost>(
        &store,
        person,
        (
            run,
            (
                query.events_after.unwrap_or(0),
                query.events_limit.unwrap_or(1000),
                &types,
            ),
        ),
        default_role,
    )
    .await?
    .ok_or_else(missing)?;
    let statements = read_person_run_statements(
        &store,
        person,
        (
            run,
            (
                query.statements_after.unwrap_or(0),
                query.statements_limit.unwrap_or(1000),
            ),
        ),
        default_role,
    )
    .await?
    .ok_or_else(missing)?;
    let output = follow_person_output::<crate::authorization::models::Action>(
        &store,
        (facts.output.as_ref(), request),
        (person, run, default_role),
        (query.output, query.output_from, query.output_limit),
    )
    .await?
    .ok_or_else(missing)?;
    Ok(Json(RunFollowRecord {
        events,
        statements: std::sync::Arc::unwrap_or_clone(statements),
        output,
    }))
}
