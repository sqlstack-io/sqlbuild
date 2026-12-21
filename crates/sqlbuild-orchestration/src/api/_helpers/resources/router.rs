//! Machine resource routes share bearer authentication and bounded request bodies.

use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};
use axum::{Extension, Router, middleware};

use crate::api::_helpers::authentication::bearer::authenticate;
use crate::api::_helpers::resources::{
    changed_builds, changes, location_health, location_work, run_reads, runs, snapshots,
    trigger_reads, warehouse_metadata,
};
use crate::api::models::ChangeFeed;
use dagnet_api::api::constants::BODY_BYTES;
use dagnet_store::store::models::ControlStore;

pub(crate) fn router(store: &ControlStore, feed: ChangeFeed) -> Router<ControlStore> {
    Router::new()
        .route(
            "/api/locations/{location_id}/targets/{target}/changes",
            get(changes::subscribe),
        )
        .route(
            "/api/locations/{location_id}/work/poll",
            post(location_work::poll),
        )
        .route(
            "/api/locations/{location_id}/work/{request_id}",
            get(location_work::result).post(location_work::complete),
        )
        .route(
            "/api/locations/{location_id}/work/{request_id}/progress",
            post(location_work::progress),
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
            "/api/locations/{location_id}/targets/{target}/triggers",
            get(trigger_reads::current),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/triggers/{trigger_id}/events",
            get(trigger_reads::events),
        )
        .route(
            "/api/locations/{location_id}/targets/{target}/triggers/{trigger_id}/ticks",
            get(trigger_reads::ticks),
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
            post(runs::heartbeat),
        )
        .route("/api/runs/{run_id}/output", post(runs::output))
        .route(
            "/api/runs/{run_id}/output/batches",
            post(runs::output_batch),
        )
        .route("/api/runs/{run_id}/recall", post(runs::recall))
        .layer(DefaultBodyLimit::max(BODY_BYTES))
        .layer(Extension(feed))
        .route_layer(middleware::from_fn_with_state(store.clone(), authenticate))
}
