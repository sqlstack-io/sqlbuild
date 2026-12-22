//! Serve the embedded web UI for every GET outside the API, falling back to its index for client routes.

use axum::Router;
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::api::constants::{API_PATH, API_PREFIX};
use crate::api::main::transport::_ui_response::ui_response;
use crate::api::models::UiAsset;
use dagnet_api::api::errors::ApiError;

/// Every path no route takes: an API path is a JSON 404, never the UI's page; anything else is a UI file or the UI's page.
pub fn serve_ui(application: Router, assets: &'static [UiAsset]) -> Router {
    application.fallback(move |method: Method, uri: Uri| async move {
        respond(assets, &method, uri.path())
    })
}

fn respond(assets: &'static [UiAsset], method: &Method, path: &str) -> Response {
    if path == API_PATH || path.starts_with(API_PREFIX) {
        return ApiError {
            status: StatusCode::NOT_FOUND,
            message: "no such API endpoint".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        }
        .into_response();
    }
    ui_response(assets, method, path)
}
