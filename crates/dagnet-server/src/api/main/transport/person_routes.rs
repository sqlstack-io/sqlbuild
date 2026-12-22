//! Mount behind the person sign-in middleware, never on the public exchange router.
use crate::access::types::AuditAccess;
use crate::api::_helpers::{
    browser::cli_login::approve,
    transport::{audit::read, server_health::details},
};
use axum::{
    Router,
    routing::{get, post},
};
use dagnet_api::api::main::access_routes::access_routes;
use dagnet_store::store::models::ControlStore;

pub fn person_routes<
    A: AuditAccess
        + crate::run_output::types::OutputAccess
        + crate::acknowledgements::types::AcknowledgementHost
        + crate::scheduler::types::TriggerOperator,
    F: crate::api::types::ServerConfiguration,
    W: crate::api::types::ChangeWatch,
>(
    key_prefix: &'static str,
    redact: crate::api::types::RedactText,
) -> Router<ControlStore>
where
    crate::api::models::DefaultRole: dagnet_auth::access::types::AmbientGrant<A>,
{
    access_routes::<A>(key_prefix)
        .route(
            "/api/control/bootstrap",
            get(crate::api::_helpers::transport::bootstrap::bootstrap::<F>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/index",
            get(crate::api::_helpers::transport::output::run_output_index::<A>),
        )
        .merge(crate::api::main::transport::output_lines_route::output_lines_route::<A>())
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/search",
            get(crate::api::_helpers::transport::output::run_output_search::<A>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/matches",
            get(crate::api::_helpers::transport::output::run_output_matches::<A>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/runs/{run_id}/output/download",
            get(crate::api::_helpers::transport::output::run_output_download::<A>),
        )
        .route(
            "/api/control/platform/events",
            get(crate::api::_helpers::transport::events::platform_events::<F, W>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/acknowledgements",
            get(crate::api::_helpers::transport::acknowledgements::acknowledgements::<A>)
                .post(crate::api::_helpers::transport::acknowledgements::acknowledge::<A>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/attention-acknowledgements",
            get(crate::api::_helpers::transport::acknowledgements::attention_acknowledgements::<A>)
                .post(
                    crate::api::_helpers::transport::acknowledgements::acknowledge_attention::<A>,
                ),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/skipped-event-dismissals",
            post(crate::api::_helpers::transport::acknowledgements::dismiss_skipped_event::<A>),
        )
        .route(
            "/api/control/triggers",
            post(crate::api::_helpers::transport::trigger_writes::change_trigger::<A>),
        )
        .route(
            "/api/control/triggers/batch",
            post(crate::api::_helpers::transport::trigger_writes::change_triggers::<A>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/ticks",
            get(crate::api::_helpers::transport::trigger_history::ticks::<A>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/ticks",
            get(crate::api::_helpers::transport::trigger_history::target_ticks::<A>),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/triggers/{trigger_id}/changes",
            get(crate::api::_helpers::transport::trigger_history::trigger_changes::<A>)
                .layer(axum::Extension(redact)),
        )
        .route(
            "/api/control/locations/{location_id}/targets/{target}/changes",
            get(crate::api::_helpers::transport::changes::subscribe_person::<W>),
        )
        .route(
            "/api/admin/server",
            get(crate::api::_helpers::transport::settings::server::<A, F>),
        )
        .route("/api/auth/cli/approve", post(approve))
        .route("/api/health/details", get(details::<A>))
        .route("/api/control/audit", get(read::<A>))
}
