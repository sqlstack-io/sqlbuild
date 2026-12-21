use crate::api::_helpers::transport::server_health::details;
use axum::{Router, routing::get};
use dagnet_auth::access::types::AccessAction;
use dagnet_store::store::models::ControlStore;
/// Mount behind the host's person sign-in, separate from public health reports.
pub fn administrator_health<A: AccessAction + Send + Sync>() -> Router<ControlStore> {
    Router::new().route("/api/health/details", get(details::<A>))
}
