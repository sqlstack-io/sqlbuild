//! A run's page follows each of its runs with one read: events, statements and, when asked, output, each on from its own cursor.

use crate::authorization::models::Action;
use crate::runs::models::SqlRunHost;
use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::_helpers::resources::person_reads::event_types;
use crate::api::models::{FollowedOutput, RunFollowQuery, RunFollowRecord, ServerFacts};
use crate::warehouse_history::main::runs::read_person_run_statements::read_person_run_statements;
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_server::api::main::transport::not_found::not_found;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::run_output::main::read_person_output_index::read_person_output_index;
use dagnet_server::run_output::main::read_person_output_page::read_person_output_page;
use dagnet_server::run_output::models::OutputPageQuery;
use dagnet_server::runs::main::person::read_person_run_events::read_person_run_events;
use dagnet_store::store::errors::ControlError;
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
    Extension(default_role): Extension<DefaultRole>,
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
    let output = match (query.output, facts.output) {
        (false, _) => FollowedOutput::NotAsked,
        (true, None) => FollowedOutput::NotKept,
        (true, Some(output)) => {
            let page = OutputPageQuery {
                from: query.output_from,
                tail: query.output_from.is_none(),
                limit: query.output_limit,
                ..OutputPageQuery::default()
            };
            let read = (person, run, default_role);
            match read_person_output_index::<crate::authorization::models::Action>(
                &store, read, None,
            )
            .await
            {
                Err(ControlError::Denied { .. }) => FollowedOutput::Refused,
                index => FollowedOutput::Read {
                    index: index?.ok_or_else(missing)?,
                    page: read_person_output_page::<crate::authorization::models::Action>(
                        &store, &output, read, &page,
                    )
                    .await?
                    .ok_or_else(missing)?,
                },
            }
        }
    };
    Ok(Json(RunFollowRecord {
        events,
        statements: std::sync::Arc::unwrap_or_clone(statements),
        output,
    }))
}
