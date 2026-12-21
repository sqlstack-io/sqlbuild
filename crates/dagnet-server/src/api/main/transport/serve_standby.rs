//! Before the control database opens, answer liveness, health and the UI, and refuse other API requests with its cause.

use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Router, middleware};
use tower_http::compression::CompressionLayer;

use crate::api::constants::{API_PATH, API_PREFIX};
use crate::api::main::transport::_ui_response::ui_response;
use crate::api::main::transport::health_routes::health_routes;
use crate::api::main::transport::identify_request::identify_request;
use crate::api::models::UiAsset;
use crate::health::constants::CONNECTING;
use crate::health::models::ServerHealth;
use dagnet_api::api::errors::ApiError;
use dagnet_store::causes::models::ControlCause;
use dagnet_store::store::errors::ControlError;

/// Serve the standby on `listener` until `done` resolves.
pub async fn serve_standby(
    listener: tokio::net::TcpListener,
    health: ServerHealth,
    (assets, redact): (&'static [UiAsset], crate::api::types::RedactText),
    done: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ControlError> {
    let application: Router = health_routes()
        .fallback(
            move |health: Extension<ServerHealth>, method: Method, uri: Uri| {
                standby_fallback(health, method, uri, assets)
            },
        )
        .layer(Extension(health.clone()))
        .layer(middleware::from_fn_with_state(
            (health, redact),
            identify_request,
        ))
        .layer(CompressionLayer::new());
    axum::serve(
        listener,
        application.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(done)
    .await?;
    Ok(())
}

async fn standby_fallback(
    Extension(health): Extension<ServerHealth>,
    method: Method,
    uri: Uri,
    assets: &'static [UiAsset],
) -> Response {
    let path: &str = uri.path();
    if path != API_PATH && !path.starts_with(API_PREFIX) {
        return ui_response(assets, &method, path);
    }
    let cause: Option<ControlCause> = health.control_cause();
    ApiError {
        status: StatusCode::SERVICE_UNAVAILABLE,
        message: cause
            .as_ref()
            .map_or_else(|| CONNECTING.to_owned(), |cause| cause.message.clone()),
        decision_id: None,
        code: None,
        field: None,
        cause,
    }
    .into_response()
}
