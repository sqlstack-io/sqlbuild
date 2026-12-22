use crate::api::main::machine::_no_output_store::no_output_store;
use crate::api::main::transport::not_found::not_found;
use crate::api::models::DefaultRole;
use crate::run_output::main::count_person_output_matches::count_person_output_matches;
use crate::run_output::main::download_person_output::download_person_output;
use crate::run_output::main::read_person_output_index::read_person_output_index;
use crate::run_output::main::read_person_output_page::read_person_output_page;
use crate::run_output::main::search_person_output::search_person_output;
use crate::run_output::models::OutputStore;
use crate::run_output::models::{
    OutputDownloadQuery, OutputIndexQuery, OutputMatches, OutputMatchesQuery, OutputPage,
    OutputPageQuery, OutputSearch, OutputSearchQuery, OutputStream, RunOutputIndex,
};
use axum::extract::Query;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::{AuditContext, AuthenticatedPerson};
use dagnet_store::store::models::ControlStore;
use futures_util::StreamExt;
use uuid::Uuid;
#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/index", operation_id = "readPersonRunOutputIndex",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path), OutputIndexQuery),
    responses((status = 200, body = RunOutputIndex), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody, description = "Needs view.evidence on every node the run selected"),
        (status = 404, description = "Run not found for a person who may view the whole target")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn run_output_index<A: crate::run_output::types::OutputAccess>(
    (State(store), Extension(context)): (State<ControlStore>, Extension<AuditContext>),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target, run_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<OutputIndexQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<RunOutputIndex>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    read_person_output_index::<A>(
        &store,
        (
            (&context, principal),
            (location_id, &target, run_id),
            default_role,
        ),
        query.node.as_deref(),
    )
    .await?
    .map(Json)
    .ok_or_else(|| not_found("run not found"))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/lines", operation_id = "readPersonRunOutputLines",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path), OutputPageQuery),
    responses((status = 200, body = OutputPage), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody, description = "Needs view.evidence on every node the run selected"),
        (status = 404, description = "Run not found for a person who may view the whole target"),
        (status = 503, body = dagnet_api::api::models::ApiErrorBody, description = "The server keeps no run output")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn run_output_lines<A: crate::run_output::types::OutputAccess>(
    (State(store), Extension(context), Extension(output)): (
        State<ControlStore>,
        Extension<AuditContext>,
        Extension<Option<OutputStore>>,
    ),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target, run_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<OutputPageQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<OutputPage>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let output = output.ok_or_else(no_output_store)?;
    read_person_output_page::<A>(
        &store,
        &output,
        (
            (&context, principal),
            (location_id, &target, run_id),
            default_role,
        ),
        &query,
    )
    .await?
    .map(Json)
    .ok_or_else(|| not_found("run not found"))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/search", operation_id = "searchPersonRunOutput",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path), OutputSearchQuery),
    responses((status = 200, body = OutputSearch), (status = 400, body = dagnet_api::api::models::ApiErrorBody, description = "Empty search text"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody, description = "Needs view.evidence on every node the run selected"),
        (status = 404, description = "Run not found for a person who may view the whole target"),
        (status = 503, body = dagnet_api::api::models::ApiErrorBody, description = "The server keeps no run output")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn run_output_search<A: crate::run_output::types::OutputAccess>(
    (State(store), Extension(context), Extension(output)): (
        State<ControlStore>,
        Extension<AuditContext>,
        Extension<Option<OutputStore>>,
    ),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target, run_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<OutputSearchQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<OutputSearch>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let output = output.ok_or_else(no_output_store)?;
    search_person_output::<A>(
        &store,
        &output,
        (
            (&context, principal),
            (location_id, &target, run_id),
            default_role,
        ),
        &query,
    )
    .await?
    .map(Json)
    .ok_or_else(|| not_found("run not found"))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/matches", operation_id = "countPersonRunOutputMatches",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path), OutputMatchesQuery),
    responses((status = 200, body = OutputMatches), (status = 400, body = dagnet_api::api::models::ApiErrorBody, description = "Empty search text"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody, description = "Needs view.evidence on every node the run selected"),
        (status = 404, description = "Run not found for a person who may view the whole target"),
        (status = 503, body = dagnet_api::api::models::ApiErrorBody, description = "The server keeps no run output")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn run_output_matches<A: crate::run_output::types::OutputAccess>(
    (State(store), Extension(context), Extension(output)): (
        State<ControlStore>,
        Extension<AuditContext>,
        Extension<Option<OutputStore>>,
    ),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target, run_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<OutputMatchesQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Json<OutputMatches>, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let output = output.ok_or_else(no_output_store)?;
    count_person_output_matches::<A>(
        &store,
        &output,
        (
            (&context, principal),
            (location_id, &target, run_id),
            default_role,
        ),
        &query,
    )
    .await?
    .map(Json)
    .ok_or_else(|| not_found("run not found"))
}

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/download", operation_id = "downloadPersonRunOutput",
    params(("location_id" = Uuid, Path), ("target" = String, Path), ("run_id" = Uuid, Path), OutputDownloadQuery),
    responses((status = 200, content_type = "text/plain", body = String, description = "The node's whole stream"),
        (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody, description = "Needs view.evidence on every node the run selected"),
        (status = 404, description = "Run not found for a person who may view the whole target"),
        (status = 503, body = dagnet_api::api::models::ApiErrorBody, description = "The server keeps no run output")),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn run_output_download<A: crate::run_output::types::OutputAccess>(
    (State(store), Extension(context), Extension(output)): (
        State<ControlStore>,
        Extension<AuditContext>,
        Extension<Option<OutputStore>>,
    ),
    Extension(default_role): Extension<DefaultRole>,
    (Path((location_id, target, run_id)), Query(query)): (
        Path<(Uuid, String, Uuid)>,
        Query<OutputDownloadQuery>,
    ),
    Extension(AuthenticatedPerson(principal, _)): Extension<AuthenticatedPerson>,
) -> Result<Response, ApiError>
where
    DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    let output = output.ok_or_else(no_output_store)?;
    let text = download_person_output::<A>(
        &store,
        &output,
        (
            (&context, principal),
            (location_id, &target, run_id),
            default_role,
        ),
        &query,
    )
    .await?
    .ok_or_else(|| not_found("run not found"))?;
    let file = format!(
        "attachment; filename=\"{run_id}-{}-{}.txt\"",
        query
            .node
            .replace(|character: char| !character.is_ascii_alphanumeric(), "_"),
        query.stream.map_or("output", OutputStream::as_str)
    );
    let mut response =
        axum::body::Body::from_stream(text.map(|chunk| chunk.map_err(std::io::Error::other)))
            .into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&file).map_err(|_| not_found("run not found"))?,
    );
    Ok(response)
}
