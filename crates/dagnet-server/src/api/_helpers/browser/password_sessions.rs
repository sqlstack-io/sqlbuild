use crate::api::models::{
    PasswordChangeRequest, PasswordLoginRequest, PasswordPersonRequest, PasswordSessionResponse,
    PersonCreated,
};
use crate::api::{
    main::{
        browser::{_session_cookies::session_cookies, _set_cookie::set_cookie},
        transport::_deny::deny,
    },
    models::BrowserNames,
};
use axum::{
    Extension, Json,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::models::AuthenticationDenial;
use dagnet_auth::access::main::people::create_password_person::create_password_person;
use dagnet_auth::access::types::AccessAction;
use dagnet_auth::credentials::constants::LOGIN_WINDOW_SECONDS;
use dagnet_auth::credentials::main::audit::reserve_authentication_attempt::reserve_authentication_attempt;
use dagnet_auth::credentials::main::sessions::login_password::login_password;
use dagnet_auth::credentials::main::sessions::revoke_session::revoke_session;
use dagnet_auth::credentials::main::sessions::set_password::set_password;
use dagnet_auth::credentials::main::sessions::verify_password::verify_password;
use dagnet_auth::credentials::models::{
    AuditContext, AuthenticationAttempt, PasswordAuthority, PasswordLogin, SessionIdentity,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};
#[utoipa::path(post, path = "/api/auth/password/login", operation_id = "loginPassword",
    request_body = PasswordLoginRequest,
    responses((status = 200, body = PasswordSessionResponse), (status = 401, body = AuthenticationDenial),
        (status = 429, body = AuthenticationDenial)))]
pub(crate) async fn login(
    Extension(names): Extension<BrowserNames>,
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
            session_cookies(response, &session, names)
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
    params(("x-csrf" = String, Header, description = "Session CSRF token")),
    responses((status = 204), (status = 401, body = AuthenticationDenial)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn logout(
    Extension(names): Extension<BrowserNames>,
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
    clear_cookies(names)
}

#[utoipa::path(post, path = "/api/auth/password", operation_id = "changePassword",
    params(("x-csrf" = String, Header, description = "Session CSRF token")),
    request_body = PasswordChangeRequest,
    responses((status = 204), (status = 401, body = AuthenticationDenial)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn change_password(
    State(store): State<ControlStore>,
    (Extension(context), Extension(names)): (Extension<AuditContext>, Extension<BrowserNames>),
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
    clear_cookies(names)
}

#[utoipa::path(post, path = "/api/auth/password/people", operation_id = "createPasswordPerson",
    params(("x-csrf" = String, Header, description = "Session CSRF token")),
    request_body = PasswordPersonRequest,
    responses((status = 200, body = PersonCreated), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, body = AuthenticationDenial), (status = 403, body = dagnet_api::api::models::ApiErrorBody)),
    security(("session" = []), ("cliSession" = [])))]
pub(crate) async fn create_person<A: AccessAction>(
    State(store): State<ControlStore>,
    Extension(context): Extension<AuditContext>,
    Extension(identity): Extension<SessionIdentity>,
    Json(request): Json<PasswordPersonRequest>,
) -> Result<Json<PersonCreated>, ApiError> {
    let principal_id = create_password_person::<A>(
        &store,
        (&context, identity.principal_id),
        (&request.name, &request.password, request.role),
    )
    .await?;
    Ok(Json(PersonCreated { principal_id }))
}

fn clear_cookies(names: BrowserNames) -> Result<Response, ApiError> {
    let mut response = StatusCode::NO_CONTENT.into_response();
    set_cookie(
        &mut response,
        (names.session_cookie, ""),
        0,
        (true, "Strict"),
    )?;
    set_cookie(&mut response, (names.csrf_cookie, ""), 0, (false, "Strict"))?;
    Ok(response)
}
