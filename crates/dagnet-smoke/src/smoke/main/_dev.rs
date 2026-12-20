//! Serve the latest committed snapshot on an ephemeral loopback port.

use std::error::Error;
use std::io::Write;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use dagnet_store::store::main::read_records::read_records;
use dagnet_store::store::models::ControlStore;
use serde_json::Value;
use tokio::net::TcpListener;

use crate::smoke::main::_publish::publish;

#[tokio::main(flavor = "current_thread")]
pub(super) async fn dev(plan: Value) -> Result<(), Box<dyn Error>> {
    let store = publish(plan).await?;
    let router = Router::new()
        .route("/api/snapshot", get(snapshot))
        .with_state(store);
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    writeln!(
        std::io::stdout().lock(),
        "http://{}",
        listener.local_addr()?
    )?;
    axum::serve(listener, router).await?;
    Ok(())
}

async fn snapshot(State(store): State<ControlStore>) -> Result<Json<Value>, StatusCode> {
    let mut rows: Vec<Value> = read_records(
        &store,
        "SELECT snapshot FROM {prefix}snapshots ORDER BY id DESC LIMIT 1",
        vec![],
    )
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut row = rows.pop().ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(row["snapshot"].take()))
}
