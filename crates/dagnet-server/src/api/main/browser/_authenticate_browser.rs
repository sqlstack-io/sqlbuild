use crate::api::{
    _helpers::browser::browser_identity::browser_credentials, main::transport::_deny::deny,
    models::BrowserNames,
};
use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::main::sessions::authenticate_session::authenticate_session;
use dagnet_auth::credentials::models::{AuthenticatedPerson, ServiceKeyIdentity};
use dagnet_store::store::models::ControlStore;
pub(in crate::api) async fn authenticate_browser(
    State((store, names)): State<(ControlStore, BrowserNames)>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if request.extensions().get::<ServiceKeyIdentity>().is_some() {
        return Ok(next.run(request).await);
    }
    let (context, bearer, access) = browser_credentials(&request, names)?;
    let identity = authenticate_session(&store, bearer, access).await?;
    let Some(identity) = identity else {
        return deny(&context);
    };
    let mut context = context;
    context.actor = format!("principal:{}", identity.principal_id);
    context.granting_role = "browser-session".into();
    request.extensions_mut().insert(context);
    request.extensions_mut().insert(AuthenticatedPerson(
        identity.principal_id,
        Some(identity.session_id),
    ));
    crate::health::main::note_request::note_request(|timings| {
        *timings
            .person_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(identity.principal_id);
    });
    request.extensions_mut().insert(identity);
    Ok(next.run(request).await)
}
