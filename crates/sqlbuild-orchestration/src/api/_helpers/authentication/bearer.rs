//! Worker reports alone can use the reserved liveness connection.
use crate::api::constants::MACHINE_RELEASE;
use crate::liveness::models::Liveness;
use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::main::tokens::authenticate_token::authenticate_token;
use dagnet_store::store::models::ControlStore;
pub(crate) async fn authenticate(
    State(store): State<ControlStore>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let liveness = request.extensions().get::<Liveness>().cloned();
    let store = &store;
    dagnet_server::api::main::machine::authenticate::authenticate(
        (store, MACHINE_RELEASE),
        request,
        async move |token, worker_report| match liveness.filter(|_| worker_report) {
            Some(handle) => handle.authenticate(token).await,
            None => authenticate_token(store, token).await,
        },
        next,
    )
    .await
}
