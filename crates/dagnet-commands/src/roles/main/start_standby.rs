use crate::argv::models::Stream;
use crate::roles::models::ApiStandby;
use crate::terminal::main::write_output::write_output;
use dagnet_server::health::models::ServerHealth;
use dagnet_store::store::errors::ControlError;
use std::net::SocketAddr;
/// Bind `address` and serve the standby on it until the returned standby is ended.
pub async fn start_standby<F: Future<Output = Result<(), ControlError>> + Send + 'static>(
    address: SocketAddr,
    health: &ServerHealth,
    serve: impl FnOnce(tokio::net::TcpListener, ServerHealth, tokio::sync::oneshot::Receiver<()>) -> F,
) -> Result<ApiStandby, ControlError> {
    drop(write_output(&[(
        Stream::Stderr,
        "Starting control API...\n",
    )]));
    let bound = std::net::TcpListener::bind(address)?;
    bound.set_nonblocking(true)?;
    let standby = tokio::net::TcpListener::from_std(bound.try_clone()?)?;
    let listener = tokio::net::TcpListener::from_std(bound)?;
    drop(write_output(&[(
        Stream::Stderr,
        &format!("Control API listening: {}\n", listener.local_addr()?),
    )]));
    let (end, ended) = tokio::sync::oneshot::channel::<()>();
    let serving = serve(standby, health.clone(), ended);
    drop(tokio::spawn(async move {
        if let Err(error) = serving.await {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Control API standby stopped: {error}\n"),
            )]));
        }
    }));
    Ok(ApiStandby { listener, end })
}
