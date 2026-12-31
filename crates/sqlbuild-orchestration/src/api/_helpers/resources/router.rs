//! Machine resource routes share bearer authentication and bounded request bodies.

use axum::routing::{get, post};
use axum::{Extension, Router};

use crate::api::_helpers::resources::{
    changed_builds, location_health, location_work, run_heartbeat, run_reads, runs, snapshots,
    trigger_reads, warehouse_metadata,
};
use crate::api::constants::MACHINE_RELEASE;
use dagnet_server::api::main::machine::machine_routes::machine_routes;
use dagnet_server::api::models::ChangeFeed;
use dagnet_server::health::models::Liveness;
use dagnet_store::store::models::ControlStore;

pub(crate) fn router(
    store: &ControlStore,
    feed: ChangeFeed<dagnet_server::changes::models::ChangeTopic>,
) -> Router<ControlStore> {
    let routes = Router::new()
        .route(
            "/api/locations/{location_id}/targets/{target}/calendars/publication",
            get(snapshots::calendar_publication),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/calendars/poll",
            post(snapshots::calendar_poll),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/calendars/complete",
            post(snapshots::calendar_complete),
        )
        .route(
            "/api/locations/{location_id}/work/poll",
            location_work::poll(),
        )
        .route(
            "/api/locations/{location_id}/work/{request_id}",
            location_work::result().merge(location_work::complete()),
        )
        .route(
            "/api/locations/{location_id}/health",
            get(location_health::recent).post(location_health::report),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata",
            post(warehouse_metadata::report),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/changed-build",
            post(changed_builds::report),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/preview-copy",
            post(warehouse_metadata::preview_copy),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/compatibility-views",
            post(warehouse_metadata::compatibility_views),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/statistics-due",
            post(warehouse_metadata::statistics_due),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/sync-due",
            post(warehouse_metadata::sync_due),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/watermark",
            post(warehouse_metadata::watermark),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/record-hashes",
            post(warehouse_metadata::record_hashes),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/record-removal",
            post(warehouse_metadata::record_removal),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/scan-tokens",
            post(warehouse_metadata::scan_tokens),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/metadata/scan-token",
            post(warehouse_metadata::scan_token),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/snapshots",
            get(snapshots::current).post(snapshots::publish),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/snapshots/metadata",
            get(snapshots::metadata),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/runs",
            get(run_reads::recent),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/runs/{run_id}/nodes",
            get(run_reads::nodes),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/runs/{run_id}/invocations",
            get(run_reads::invocations),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/runs/{run_id}/recall/{view}",
            get(run_reads::recall),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/recall-deliveries",
            get(run_reads::recall_deliveries),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/recall-deliveries/page",
            get(run_reads::recall_delivery_page),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/recall-deliveries/runs",
            get(run_reads::recall_delivery_runs),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/triggers",
            get(trigger_reads::current),
        )
        .route("/api/runs/{run_id}/execution", get(runs::execution))
        .route(
            dagnet_server::api::constants::RUN_EVENT_PATH,
            post(runs::report),
        )
        .route(
            "/api/runs/{run_id}/events/batches",
            post(runs::report_batch),
        )
        .route(
            dagnet_server::api::constants::HEARTBEAT_PATH,
            post(run_heartbeat::heartbeat),
        )
        .route("/api/runs/{run_id}/output", post(runs::output))
        .route("/api/runs/{run_id}/recall", post(runs::recall));
    machine_routes::<
        crate::api::models::ServerFacts,
        Liveness,
        crate::node_states::models::NodeStatesWatch,
        crate::platform::models::LocationWorkRecord,
    >(store, MACHINE_RELEASE, routes)
    .layer(Extension(feed))
}
