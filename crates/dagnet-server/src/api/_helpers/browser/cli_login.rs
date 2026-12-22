//! Only the exchange secret can receive a CLI credential; a browser person approves it.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::{Extension, Json};

use crate::api::main::browser::_session_header::session_header;
use crate::api::main::transport::_deny::deny;
use crate::api::models::{
    BrowserLoginMethod, CliLoginApprovalRequest, CliLoginClaimRequest, CliLoginSessionResponse,
    CliLoginStartRequest, LoginPage,
};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::AuthenticationDenial;
use dagnet_auth::credentials::main::audit::reserve_authentication_attempt::reserve_authentication_attempt;
use dagnet_auth::credentials::main::cli_login::approve_login::approve_login;
use dagnet_auth::credentials::main::cli_login::claim_login::claim_login;
use dagnet_auth::credentials::main::cli_login::start_login::start_login;
use dagnet_auth::credentials::models::{
    AuditContext, AuthenticatedPerson, AuthenticationAttempt, ClaimedLogin, ServiceKeyIdentity,
    StartedLogin,
};
use dagnet_store::store::models::ControlStore;

pub(crate) async fn page(
    Extension(settings): Extension<LoginPage>,
    Extension(method): Extension<BrowserLoginMethod>,
) -> Response {
    let method = match method {
        BrowserLoginMethod::Password => "password",
        BrowserLoginMethod::Oidc => "oidc",
        BrowserLoginMethod::Proxy => "proxy",
    };
    let mut response = Html(
        include_str!("cli_login.html")
            .replace("__LOGIN_METHOD__", method)
            .replace("__PRODUCT__", settings.product)
            .replace("__COMMAND__", settings.command),
    )
    .into_response();
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY,
        header::HeaderValue::from_static("default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'"));
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("no-referrer"),
    );
    response
}

pub(crate) async fn script(Extension(settings): Extension<LoginPage>) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("cli_login.js")
            .replace("__PRODUCT__", settings.product)
            .replace("__COMMAND__", settings.command)
            .replace("__CSRF_COOKIE__", settings.browser.csrf_cookie)
            .replace("__CSRF_HEADER__", settings.browser.csrf_header)
            .replace("__RETURN_COOKIE__", settings.return_cookie),
    )
}

#[utoipa::path(post, path = "/api/auth/cli/start", operation_id = "startCliLogin",
    request_body = CliLoginStartRequest, responses((status = 200, body = StartedLogin),
    (status = 429, body = AuthenticationDenial)))]
pub(crate) async fn start(
    State(store): State<ControlStore>,
    Extension(context): Extension<AuditContext>,
    Json(request): Json<CliLoginStartRequest>,
) -> Result<Response, ApiError> {
    let (_, allowed) =
        reserve_authentication_attempt(&store, &context, AuthenticationAttempt::IdentityProvider)
            .await?;
    if !allowed {
        let mut response = deny(&context)?;
        *response.status_mut() = StatusCode::TOO_MANY_REQUESTS;
        return Ok(response);
    }
    Ok(Json(start_login(&store, &context, &request.client_hash).await?).into_response())
}

#[utoipa::path(post, path = "/api/auth/cli/approve", operation_id = "approveCliLogin",
    request_body = CliLoginApprovalRequest, security(("session" = []), ("proxy" = [])),
    responses((status = 204), (status = 401, body = AuthenticationDenial)))]
pub(crate) async fn approve(
    State(store): State<ControlStore>,
    (Extension(context), Extension(person), service_account): (
        Extension<AuditContext>,
        Extension<AuthenticatedPerson>,
        Option<Extension<ServiceKeyIdentity>>,
    ),
    headers: HeaderMap,
    Json(request): Json<CliLoginApprovalRequest>,
) -> Result<Response, ApiError> {
    if service_account.is_none()
        && !session_header(&headers)
        && approve_login(
            &store,
            &context,
            person,
            (&request.browser_code, request.approve),
        )
        .await?
    {
        Ok(StatusCode::NO_CONTENT.into_response())
    } else {
        deny(&context)
    }
}

#[utoipa::path(post, path = "/api/auth/cli/claim", operation_id = "claimCliLogin",
    request_body = CliLoginClaimRequest, responses((status = 200, body = CliLoginSessionResponse),
    (status = 202), (status = 401, body = AuthenticationDenial)))]
pub(crate) async fn claim(
    State(store): State<ControlStore>,
    Extension(context): Extension<AuditContext>,
    Json(request): Json<CliLoginClaimRequest>,
) -> Result<Response, ApiError> {
    match claim_login(&store, &context, (request.flow_id, &request.client_secret)).await? {
        ClaimedLogin::Pending => Ok(StatusCode::ACCEPTED.into_response()),
        ClaimedLogin::Unavailable => deny(&context),
        ClaimedLogin::Authenticated(session) => Ok(Json(CliLoginSessionResponse {
            identity: session.identity,
            bearer: session.bearer,
        })
        .into_response()),
    }
}
