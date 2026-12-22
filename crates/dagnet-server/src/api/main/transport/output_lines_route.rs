use axum::{Router, routing::get};
use dagnet_store::store::models::ControlStore;
/// Only the lines endpoint is also available on the limited run reader.
pub fn output_lines_route<A: crate::run_output::types::OutputAccess>() -> Router<ControlStore>
where
    crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    Router::new().route(
        "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/lines",
        get(crate::api::_helpers::transport::output::run_output_lines::<A>),
    )
}
