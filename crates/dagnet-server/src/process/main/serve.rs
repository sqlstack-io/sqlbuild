//! Stop accepting on shutdown or background role exit, then drain the request writer.
use crate::health::main::drain_server_requests::drain_server_requests;
use axum::Router;
use dagnet_store::store::errors::ControlError;
use tokio::sync::watch;
use tokio::task::JoinSet;

pub async fn serve(
    (listener, application): (tokio::net::TcpListener, Router),
    (ready, shutdown, stop): (
        impl FnOnce() + Send + 'static,
        impl Future<Output = ()> + Send + 'static,
        watch::Sender<bool>,
    ),
    (recording, stop_recording): (
        impl Future<Output = ()> + Send + 'static,
        watch::Sender<bool>,
    ),
    start_roles: impl FnOnce() -> JoinSet<Result<(), ControlError>>,
) -> Result<(), ControlError> {
    let server = axum::serve(
        listener,
        application.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown.await;
        stop.send_replace(true);
    });
    let mut writer = tokio::task::JoinSet::new();
    writer.spawn(recording);
    let recording = (writer, stop_recording);
    let mut roles = start_roles();
    ready();
    let served = async {
        tokio::select! {
            result = async { server.await } => { result?; Ok(()) },
            Some(ended) = roles.join_next() => ended?,
        }
    }
    .await;
    drain_server_requests(recording).await;
    served
}
