use crate::api::{
    main::{
        browser::{
            _browser_cookie::browser_cookie, _session_cookies::session_cookies,
            _set_cookie::set_cookie,
        },
        identity::{_oidc_client::oidc_client, _verify_oidc_code::verify_oidc_code},
        transport::_deny::deny,
    },
    models::{ExternalIdentityResponse, LoginPage, OidcCallback, OidcRuntime},
};
use axum::{Extension, Json};
use dagnet_auth::credentials::models::IssuedSession;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::AuthenticationDenial;
use dagnet_auth::credentials::constants::OIDC_FLOW_SECONDS;
use dagnet_auth::credentials::main::audit::reserve_authentication_attempt::reserve_authentication_attempt;
use dagnet_auth::credentials::main::sessions::authenticate_bound_person::authenticate_bound_person;
use dagnet_auth::credentials::main::sessions::claim_oidc_flow::claim_oidc_flow;
use dagnet_auth::credentials::main::sessions::create_oidc_flow::create_oidc_flow;
use dagnet_auth::credentials::models::{AuditContext, AuthenticationAttempt, OidcFlowStart};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use openidconnect::core::CoreAuthenticationFlow;
use openidconnect::{CsrfToken, Nonce, PkceCodeChallenge};
#[utoipa::path(get, path = "/api/auth/oidc/login", operation_id = "loginOidc",
    description = "Begins a browser-bound code flow with S256 PKCE; no account provisioning or grants.",
    responses((status = 303), (status = 401, body = AuthenticationDenial), (status = 429, body = AuthenticationDenial)))]
pub(crate) async fn login(
    State(store): State<ControlStore>,
    (Extension(runtime), Extension(page)): (Extension<Arc<OidcRuntime>>, Extension<LoginPage>),
    Extension(context): Extension<AuditContext>,
) -> Result<Response, ApiError> {
    let (_, allowed) =
        reserve_authentication_attempt(&store, &context, AuthenticationAttempt::IdentityProvider)
            .await?;
    if !allowed {
        let mut response = deny(&context)?;
        *response.status_mut() = StatusCode::TOO_MANY_REQUESTS;
        return Ok(response);
    }
    let client = match oidc_client(&runtime).await {
        Ok(client) => client,
        Err(_) => return deny(&context),
    };
    let (challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state, nonce) = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .set_pkce_challenge(challenge)
        .url();
    let flow = OidcFlowStart {
        state,
        nonce,
        pkce_verifier,
        browser: CsrfToken::new_random(),
    };
    create_oidc_flow(&store, &context, &runtime.configuration_id, &flow).await?;
    let mut response = Redirect::to(url.as_str()).into_response();
    set_cookie(
        &mut response,
        (page.flow_cookie, flow.browser.secret()),
        OIDC_FLOW_SECONDS,
        (true, "Lax"),
    )?;
    Ok(response)
}

#[utoipa::path(get, path = "/api/auth/oidc/callback", operation_id = "oidcIdentity",
    description = "Validates one browser-bound code and issues a bounded browser session for an explicitly bound person; no provisioning, personal API tokens or implicit grants.",
    responses((status = 200, body = ExternalIdentityResponse), (status = 401, body = AuthenticationDenial)))]
pub(crate) async fn callback(
    State(store): State<ControlStore>,
    (Extension(runtime), Extension(page)): (Extension<Arc<OidcRuntime>>, Extension<LoginPage>),
    Extension(context): Extension<AuditContext>,
    (headers, Query(request)): (HeaderMap, Query<OidcCallback>),
) -> Result<Response, ApiError> {
    let Some(state) = request.state else {
        return deny(&context);
    };
    let Some(flow) = claim_oidc_flow(
        &store,
        &context,
        &runtime.configuration_id,
        (
            state.secret(),
            browser_cookie(&headers, page.flow_cookie).unwrap_or_default(),
        ),
    )
    .await?
    else {
        return deny(&context);
    };
    let identity = match request.code {
        Some(code) => verify_oidc_code(&runtime, code, flow).await,
        None => Err(ControlError::Invalid(
            "OIDC authorization was not completed".into(),
        )),
    };
    let mut response = match identity {
        Ok((subject, groups)) => match runtime.settings.identities.get(&subject).copied() {
            Some(principal) => {
                if let Some(session) =
                    authenticate_bound_person(&store, &context, (principal, &groups)).await?
                {
                    external_session(session, page)?
                } else {
                    deny(&context)?
                }
            }
            None => deny(&context)?,
        },
        Err(_) => deny(&context)?,
    };
    if browser_cookie(&headers, page.return_cookie) == Some("1") {
        set_cookie(&mut response, (page.return_cookie, ""), 0, (false, "Lax"))?;
        if response.status().is_success() {
            *response.status_mut() = StatusCode::SEE_OTHER;
            response.headers_mut().insert(
                header::LOCATION,
                header::HeaderValue::from_static("/auth/cli"),
            );
            *response.body_mut() = axum::body::Body::empty();
        }
    }
    set_cookie(&mut response, (page.flow_cookie, ""), 0, (true, "Lax"))?;
    Ok(response)
}
fn external_session(session: IssuedSession, page: LoginPage) -> Result<Response, ApiError> {
    let response = Json(ExternalIdentityResponse {
        principal_id: session.identity.principal_id,
        session_id: session.identity.session_id,
        expires_at: session.identity.expires_at,
        csrf_token: session.csrf.clone(),
    })
    .into_response();
    session_cookies(response, &session, page.browser)
}
