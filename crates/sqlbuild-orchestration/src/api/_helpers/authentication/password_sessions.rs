//! Password endpoints return an HttpOnly cookie, never a browser-readable session bearer.
use crate::api::constants::BROWSER_NAMES;
use crate::api::constants::LOGIN_PAGE;
use dagnet_server::api::models::BrowserOrigin;
use dagnet_server::api::{
    constants::PASSWORD_BODY_BYTES, main::browser::cli_approval_routes::cli_approval_routes,
};
use dagnet_server::api::{
    main::browser::cli_login_routes::cli_login_routes, models::BrowserLoginMethod,
};

use crate::authorization::constants::SERVICE_KEY_PREFIX;
use crate::authorization::models::Action;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router, middleware};
use dagnet_api::api::main::access_routes::access_routes;
use dagnet_server::api::main::identity::service_key_routes::service_key_routes;

use crate::api::constants::{PASSWORD_COOKIE, PASSWORD_CSRF_COOKIE};
use crate::api::main::parse_origin::parse_origin;
use crate::api::models::{
    PasswordChangeRequest, PasswordLoginRequest, PasswordPersonRequest, PasswordSessionResponse,
    PersonCreated,
};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::AuthenticationDenial;
use dagnet_auth::access::main::people::create_password_person::create_password_person;
use dagnet_auth::credentials::constants::LOGIN_WINDOW_SECONDS;
use dagnet_auth::credentials::main::audit::reserve_authentication_attempt::reserve_authentication_attempt;
use dagnet_auth::credentials::main::sessions::login_password::login_password;
use dagnet_auth::credentials::main::sessions::revoke_session::revoke_session;
use dagnet_auth::credentials::main::sessions::set_password::set_password;
use dagnet_auth::credentials::main::sessions::verify_password::verify_password;
use dagnet_auth::credentials::models::{
    AuditContext, AuthenticationAttempt, PasswordAuthority, PasswordLogin, SessionIdentity,
};
use dagnet_server::api::main::transport::deny::deny;
use dagnet_server::api::main::{
    browser::authenticate_browser::authenticate_browser, browser::guard::guard,
    browser::session_cookies::session_cookies, browser::set_cookie::set_cookie,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Session-authenticated person routes, plus routes acting on the caller's own session.
pub(crate) fn protected(store: &ControlStore) -> Router<ControlStore> {
    service_key_routes(
        store,
        person_routes().route_layer(middleware::from_fn_with_state(
            (store.clone(), BROWSER_NAMES),
            authenticate_browser,
        )),
        SERVICE_KEY_PREFIX,
        false,
    )
    .merge(session_routes(store))
}

/// Routes that act on the caller's own session.
pub(crate) fn session_routes(store: &ControlStore) -> Router<ControlStore> {
    Router::new()
        .route("/api/auth/session", get(current))
        .route("/api/auth/logout", post(logout))
        .route_layer(middleware::from_fn_with_state(
            (store.clone(), BROWSER_NAMES),
            authenticate_browser,
        ))
        .layer(DefaultBodyLimit::max(PASSWORD_BODY_BYTES))
}

/// Person operations; the caller layers the authentication that identifies the person.
pub(crate) fn person_routes() -> Router<ControlStore> {
    access_routes::<Action>(SERVICE_KEY_PREFIX)
        .merge(cli_approval_routes())
        .route(
            "/api/health/details",
            get(crate::api::_helpers::resources::server_health::details),
        )
        .route(
            "/api/control/bootstrap",
            get(crate::api::_helpers::resources::person_bootstrap::read),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/changes",
            get(crate::api::_helpers::resources::changes::subscribe_person),
        )
        .route(
            "/api/control/audit",
            get(crate::api::_helpers::resources::audit::read),
        )
        .route(
            "/api/admin/server",
            get(crate::api::_helpers::resources::administrators::server),
        )
        .route(
            "/api/admin/locations/{location_id}/targets/{target}/roles",
            get(crate::api::_helpers::resources::administrators::definitions),
        )
        .route(
            "/api/control/runs",
            post(crate::api::_helpers::resources::person_operations::request_job),
        )
        .route(
            "/api/control/runs/adhoc",
            post(crate::api::_helpers::resources::person_operations::request_adhoc),
        )
        .route(
            "/api/control/runs/adhoc/check",
            post(crate::api::_helpers::resources::person_operations::check_adhoc),
        )
        .route(
            "/api/control/runs/cancel",
            post(crate::api::_helpers::resources::person_operations::cancel_run),
        )
        .route(
            "/api/control/runs/rerun",
            post(crate::api::_helpers::resources::person_operations::rerun),
        )
        .route(
            "/api/control/runs/retry-member",
            post(crate::api::_helpers::resources::person_operations::retry_member),
        )
        .route(
            "/api/control/runs/cancel-member",
            post(crate::api::_helpers::resources::person_operations::cancel_member),
        )
        .route(
            "/api/control/runs/{run_id}/confirm-stopped",
            post(crate::api::_helpers::resources::person_operations::confirm_stopped),
        )
        .route(
            "/api/control/triggers",
            post(crate::api::_helpers::resources::person_operations::change_trigger),
        )
        .route(
            "/api/control/triggers/batch",
            post(crate::api::_helpers::resources::person_operations::change_triggers),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/connection-tests",
            post(crate::api::_helpers::resources::person_location_work::request),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/warehouse-syncs",
            post(crate::api::_helpers::resources::person_location_work::request_sync),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/republish",
            post(crate::api::_helpers::resources::person_republish::request),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/republish/{request_id}",
            get(crate::api::_helpers::resources::person_republish::read),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/discovered",
            get(crate::api::_helpers::resources::person_republish::discovered),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/connection-tests/{request_id}",
            get(crate::api::_helpers::resources::person_location_work::result),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/previews",
            post(crate::api::_helpers::resources::person_location_work::request_model_preview),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/previews/{request_id}",
            get(crate::api::_helpers::resources::person_location_work::preview_result),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/plans",
            post(crate::api::_helpers::resources::person_plans::request),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}",
            get(crate::api::_helpers::resources::person_plans::read),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/leave",
            post(crate::api::_helpers::resources::person_plans::leave),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/cancel",
            post(crate::api::_helpers::resources::person_plans::cancel),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/summary",
            get(crate::api::_helpers::resources::person_plans::summary),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/rows",
            get(crate::api::_helpers::resources::person_plans::rows),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/plans/{request_id}/diff",
            get(crate::api::_helpers::resources::person_plans::diff),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs",
            get(crate::api::_helpers::resources::person_operations::recent_runs),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/acknowledgements",
            get(crate::api::_helpers::resources::person_operations::acknowledgements)
                .post(crate::api::_helpers::resources::person_operations::acknowledge),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/attention-acknowledgements",
            get(crate::api::_helpers::resources::person_operations::attention_acknowledgements)
                .post(crate::api::_helpers::resources::person_operations::acknowledge_attention),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/skipped-event-dismissals",
            post(crate::api::_helpers::resources::person_operations::dismiss_skipped_event),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/nodes",
            get(crate::api::_helpers::resources::person_reads::run_nodes),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/node-changes",
            get(crate::api::_helpers::resources::person_reads::run_node_changes),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/family",
            get(crate::api::_helpers::resources::person_reads::run_family),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/root-failures",
            get(crate::api::_helpers::resources::person_reads::run_root_failures),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/edges",
            get(crate::api::_helpers::resources::person_reads::run_edges),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/nodes",
            get(crate::api::_helpers::resources::person_reads::nodes),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/node-states",
            get(crate::api::_helpers::resources::person_reads::node_states),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/jobs",
            get(crate::api::_helpers::resources::person_reads::jobs),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/jobs/{job_key}",
            get(crate::api::_helpers::resources::person_reads::job),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/providers",
            get(crate::api::_helpers::resources::person_reads::providers),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/triggers",
            get(crate::api::_helpers::resources::person_reads::triggers),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/ticks",
            get(crate::api::_helpers::resources::person_reads::ticks),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/ticks",
            get(crate::api::_helpers::resources::person_reads::target_ticks),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/changes",
            get(crate::api::_helpers::resources::person_reads::trigger_changes),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/sensor",
            get(crate::api::_helpers::resources::person_reads::sensor_state),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/sensors/{name}/events",
            get(crate::api::_helpers::resources::person_reads::sensor_events),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/snapshots",
            get(crate::api::_helpers::resources::person_reads::snapshots),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/health",
            get(crate::api::_helpers::resources::person_reads::health),
        )
        .route(
            "/api/control/platform/problems",
            get(crate::api::_helpers::resources::person_reads::problems),
        )
        .route(
            "/api/control/platform/events",
            get(crate::api::_helpers::resources::person_reads::platform_events),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/column-lineage",
            get(crate::api::_helpers::resources::person_operations::column_lineage),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/selection",
            get(crate::api::_helpers::resources::person_selection::evaluate),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/selection/vocabulary",
            get(crate::api::_helpers::resources::person_selection::vocabulary),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/selection/variables",
            get(crate::api::_helpers::resources::person_selection::variables),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/selection/runs",
            get(crate::api::_helpers::resources::person_selection::past_runs),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/catalog",
            get(crate::api::_helpers::resources::person_operations::catalog),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/statistics",
            get(crate::api::_helpers::resources::person_operations::statistics),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/fingerprint",
            get(crate::api::_helpers::resources::person_operations::fingerprint),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/node-status",
            get(crate::api::_helpers::resources::person_operations::node_status),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/events",
            get(crate::api::_helpers::resources::person_reads::run_events),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/lost-run-blocks",
            get(crate::api::_helpers::resources::person_reads::lost_run_blocks),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/cost",
            get(crate::api::_helpers::resources::person_reads::cost_summary),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/cost/selection",
            get(crate::api::_helpers::resources::person_cost::cost_selection),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/cost/series",
            get(crate::api::_helpers::resources::person_cost::cost_series),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/cost",
            get(crate::api::_helpers::resources::person_reads::node_costs),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/follow",
            get(crate::api::_helpers::resources::person_run_follow::follow_run),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/cost",
            get(crate::api::_helpers::resources::person_reads::run_cost),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/warehouses",
            get(crate::api::_helpers::resources::person_reads::run_warehouses),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/ignored-audits",
            get(crate::api::_helpers::resources::person_reads::run_ignored_audits),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/statements",
            get(crate::api::_helpers::resources::person_reads::run_statements),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/statements/sql",
            get(crate::api::_helpers::resources::person_reads::run_statement_sql),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/checks/{result_id}/evidence",
            get(crate::api::_helpers::resources::person_reads::run_check_evidence),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output",
            get(crate::api::_helpers::resources::person_reads::run_output),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/index",
            get(crate::api::_helpers::resources::person_reads::run_output_index),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/lines",
            get(crate::api::_helpers::resources::person_reads::run_output_lines),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/search",
            get(crate::api::_helpers::resources::person_reads::run_output_search),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/matches",
            get(crate::api::_helpers::resources::person_reads::run_output_matches),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/download",
            get(crate::api::_helpers::resources::person_reads::run_output_download),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/nodes/{node_key}/error",
            get(crate::api::_helpers::resources::person_reads::run_node_error),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/node-errors",
            post(crate::api::_helpers::resources::person_reads::run_node_errors),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/runs",
            get(crate::api::_helpers::resources::person_reads::node_runs),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/nodes/{node_key}/sql",
            get(crate::api::_helpers::resources::person_node_sql::read),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/checks",
            get(crate::api::_helpers::resources::person_checks::list),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}",
            get(crate::api::_helpers::resources::person_checks::history),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}/sql",
            get(crate::api::_helpers::resources::person_checks::sql),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/checks/{binding_key}/results/{event_id}/evidence",
            get(crate::api::_helpers::resources::person_checks::evidence),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/maintenance",
            get(crate::api::_helpers::resources::person_maintenance::read),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/lost-run-blocks",
            get(crate::api::_helpers::resources::person_maintenance::lost_run_blocks),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/microbatches/{model}",
            get(crate::api::_helpers::resources::person_maintenance::coverage),
        )
        .layer(DefaultBodyLimit::max(PASSWORD_BODY_BYTES))
}

pub(crate) fn router(
    store: &ControlStore,
    origin: String,
) -> Result<Router<ControlStore>, ControlError> {
    let origin = BrowserOrigin(parse_origin(&origin, "password")?);
    let protected = protected(store).merge(
        Router::new()
            .route("/api/auth/password", post(change_password))
            .route("/api/auth/password/people", post(create_person))
            .route_layer(middleware::from_fn_with_state(
                (store.clone(), BROWSER_NAMES),
                authenticate_browser,
            )),
    );
    Ok(protected
        .route("/api/auth/password/login", post(login))
        .merge(cli_login_routes(BrowserLoginMethod::Password, LOGIN_PAGE))
        .layer(DefaultBodyLimit::max(PASSWORD_BODY_BYTES))
        .layer(middleware::from_fn_with_state(BROWSER_NAMES, guard))
        .layer(Extension(origin)))
}

#[utoipa::path(post, path = "/api/auth/password/login", operation_id = "loginPassword",
    request_body = PasswordLoginRequest,
    responses((status = 200, body = PasswordSessionResponse), (status = 401, body = AuthenticationDenial),
        (status = 429, body = AuthenticationDenial)))]
pub(crate) async fn login(
    State(store): State<ControlStore>,
    Extension(context): Extension<AuditContext>,
    Json(request): Json<PasswordLoginRequest>,
) -> Result<Response, ApiError> {
    match login_password(&store, &context, (&request.username, &request.password)).await? {
        PasswordLogin::Authenticated(session) => {
            let response = Json(PasswordSessionResponse {
                identity: session.identity.clone(),
                csrf_token: session.csrf.clone(),
            })
            .into_response();
            session_cookies(response, &session, BROWSER_NAMES)
        }
        PasswordLogin::Denied { throttled } => {
            let mut response = (
                if throttled {
                    StatusCode::TOO_MANY_REQUESTS
                } else {
                    StatusCode::UNAUTHORIZED
                },
                Json(AuthenticationDenial {
                    error: "authentication rejected".into(),
                    request_id: context.request_id,
                }),
            )
                .into_response();
            if throttled {
                response.headers_mut().insert(
                    header::RETRY_AFTER,
                    HeaderValue::from_str(&LOGIN_WINDOW_SECONDS.to_string()).map_err(|_| {
                        ControlError::Invalid("invalid login retry interval".into())
                    })?,
                );
            }
            Ok(response)
        }
    }
}

#[utoipa::path(get, path = "/api/auth/session", operation_id = "currentSession",
    responses((status = 200, body = SessionIdentity), (status = 401, body = AuthenticationDenial)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn current(
    Extension(identity): Extension<SessionIdentity>,
) -> Json<SessionIdentity> {
    Json(identity)
}

#[utoipa::path(post, path = "/api/auth/logout", operation_id = "logoutSession",
    params(("x-sqb-csrf" = String, Header, description = "Session CSRF token")),
    responses((status = 204), (status = 401, body = AuthenticationDenial)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn logout(
    State(store): State<ControlStore>,
    Extension(context): Extension<AuditContext>,
    Extension(identity): Extension<SessionIdentity>,
) -> Result<Response, ApiError> {
    let (transaction, _) = revoke_session(
        begin(&store, TransactionMode::Write).await?,
        &context,
        (identity.principal_id, Some(identity.session_id)),
    )
    .await?;
    commit(transaction).await?;
    clear_cookies()
}

#[utoipa::path(post, path = "/api/auth/password", operation_id = "changePassword",
    params(("x-sqb-csrf" = String, Header, description = "Session CSRF token")),
    request_body = PasswordChangeRequest,
    responses((status = 204), (status = 401, body = AuthenticationDenial)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn change_password(
    State(store): State<ControlStore>,
    Extension(context): Extension<AuditContext>,
    Extension(identity): Extension<SessionIdentity>,
    Json(request): Json<PasswordChangeRequest>,
) -> Result<Response, ApiError> {
    let (_, allowed) = reserve_authentication_attempt(
        &store,
        &context,
        AuthenticationAttempt::Reauthenticate(identity.principal_id),
    )
    .await?;
    if !allowed {
        return deny(&context);
    }
    let Some(proof) =
        verify_password(&store, identity.principal_id, &request.current_password).await?
    else {
        return deny(&context);
    };
    set_password(
        &store,
        &context,
        PasswordAuthority::Reauthenticated {
            proof,
            session_id: identity.session_id,
        },
        &request.new_password,
    )
    .await?;
    clear_cookies()
}

#[utoipa::path(post, path = "/api/auth/password/people", operation_id = "createPasswordPerson",
    params(("x-sqb-csrf" = String, Header, description = "Session CSRF token")),
    request_body = PasswordPersonRequest,
    responses((status = 200, body = PersonCreated), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, body = AuthenticationDenial), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn create_person(
    State(store): State<ControlStore>,
    Extension(context): Extension<AuditContext>,
    Extension(identity): Extension<SessionIdentity>,
    Json(request): Json<PasswordPersonRequest>,
) -> Result<Json<PersonCreated>, ApiError> {
    let principal_id = create_password_person::<Action>(
        &store,
        (&context, identity.principal_id),
        (&request.name, &request.password, request.role),
    )
    .await?;
    Ok(Json(PersonCreated { principal_id }))
}

fn clear_cookies() -> Result<Response, ApiError> {
    let mut response = StatusCode::NO_CONTENT.into_response();
    set_cookie(&mut response, (PASSWORD_COOKIE, ""), 0, (true, "Strict"))?;
    set_cookie(
        &mut response,
        (PASSWORD_CSRF_COOKIE, ""),
        0,
        (false, "Strict"),
    )?;
    Ok(response)
}
