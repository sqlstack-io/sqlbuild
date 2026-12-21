//! Before the control database opens, answer liveness, health and the UI, and refuse other API requests with its cause.

use crate::api::_helpers::resources::ui_assets::UI_ASSETS;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::errors::ControlError;

/// Serve the standby on `listener` until `done` resolves.
pub async fn serve_standby(
    listener: tokio::net::TcpListener,
    health: ServerHealth,
    done: impl Future<Output = ()> + Send + 'static,
) -> Result<(), ControlError> {
    dagnet_server::api::main::transport::serve_standby::serve_standby(
        listener,
        health,
        (
            UI_ASSETS,
            sqlbuild_core::redaction::main::redact_text::redact_text,
        ),
        done,
    )
    .await
}
