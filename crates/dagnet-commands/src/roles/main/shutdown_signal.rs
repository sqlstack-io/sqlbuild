use crate::roles::models::ShutdownSignals;
use dagnet_store::store::errors::ControlError;
/// The first SIGINT, SIGTERM or SIGHUP.
pub async fn shutdown_signal() -> Result<(), ControlError> {
    ShutdownSignals::listen()?.next(true).await
}
