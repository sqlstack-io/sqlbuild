use crate::argv::models::Stream;
use crate::roles::constants::FORCED_WORKER_STOP;
use crate::roles::models::ShutdownSignals;
use crate::terminal::main::write_output::write_output;
use dagnet_store::store::errors::ControlError;
use tokio::sync::watch;
use tokio::task::JoinSet;
/// Stop sibling roles on a signal or role failure, then drain their shutdown results; a second SIGINT or SIGTERM meanwhile kills the workers' process groups at once instead of waiting for them.
pub async fn supervise_control_roles(
    mut tasks: JoinSet<Result<(), ControlError>>,
    stop: watch::Sender<bool>,
    kill: impl Fn(),
) -> Result<(), ControlError> {
    let mut signals: ShutdownSignals = ShutdownSignals::listen()?;
    let mut result = tokio::select! {
        result = tasks.join_next() => match result {
            Some(result) => result.map_err(ControlError::from).and_then(std::convert::identity),
            None => Ok(()),
        },
        result = signals.next(true) => result,
    };
    stop.send_replace(true);
    let mut forced: bool = false;
    loop {
        tokio::select! {
            joined = tasks.join_next() => {
                let Some(joined) = joined else {
                    break;
                };
                let joined = joined
                    .map_err(ControlError::from)
                    .and_then(std::convert::identity);
                result = result.and(joined);
            }
            signalled = signals.next(false), if !forced => {
                signalled?;
                forced = true;
                drop(write_output(&[(Stream::Stderr, FORCED_WORKER_STOP)]));
                kill();
            }
        }
    }
    result
}
