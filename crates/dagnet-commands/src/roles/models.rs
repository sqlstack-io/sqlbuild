/// SIGINT, SIGTERM and SIGHUP, listened for from the first request to stop until the process ends, so a second is never missed.
#[derive(Debug)]
pub(crate) struct ShutdownSignals {
    #[cfg(unix)]
    pub(crate) interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    pub(crate) terminate: tokio::signal::unix::Signal,
    #[cfg(unix)]
    pub(crate) hangup: tokio::signal::unix::Signal,
}
/// The server's bound address while its standby answers there, until the control API takes it over.
#[derive(Debug)]
pub struct ApiStandby {
    /// The API's own handle on the bound socket.
    pub listener: tokio::net::TcpListener,
    /// Ends the standby, which finishes its open requests first.
    pub end: tokio::sync::oneshot::Sender<()>,
}
