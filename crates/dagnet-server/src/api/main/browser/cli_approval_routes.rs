use crate::api::_helpers::browser::cli_login::approve;
use axum::{Router, routing::post};
use dagnet_store::store::models::ControlStore;
/// Mount only behind the person sign-in middleware, never on the public exchange router.
pub fn cli_approval_routes() -> Router<ControlStore> {
    Router::new().route("/api/auth/cli/approve", post(approve))
}
