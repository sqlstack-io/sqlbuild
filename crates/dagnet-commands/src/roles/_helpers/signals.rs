use crate::roles::models::ShutdownSignals;
use dagnet_store::store::errors::ControlError;
impl ShutdownSignals {
    /// Listen for SIGINT, SIGTERM and SIGHUP from now on.
    pub(crate) fn listen() -> Result<Self, ControlError> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Ok(Self {
                interrupt: signal(SignalKind::interrupt())?,
                terminate: signal(SignalKind::terminate())?,
                hangup: signal(SignalKind::hangup())?,
            })
        }
        #[cfg(not(unix))]
        Ok(Self {})
    }

    /// The next SIGINT or SIGTERM, or SIGHUP too when `hang_up`: a closed terminal stops the process as SIGTERM does, but a repeated hang-up never forces a shutdown already under way.
    pub(crate) async fn next(&mut self, hang_up: bool) -> Result<(), ControlError> {
        #[cfg(unix)]
        tokio::select! {
            _ = self.interrupt.recv() => {},
            _ = self.terminate.recv() => {},
            _ = self.hangup.recv(), if hang_up => {},
        }
        #[cfg(not(unix))]
        {
            let _ = hang_up;
            tokio::signal::ctrl_c().await?;
        }
        Ok(())
    }
}
