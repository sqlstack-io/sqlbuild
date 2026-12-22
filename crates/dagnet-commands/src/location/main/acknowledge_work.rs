use crate::argv::models::Stream;
use crate::location::_helpers::answers::count_work_answer;
use crate::location::models::WorkRefusals;
use crate::terminal::main::write_output::write_output;
use dagnet_api::api::errors::ClientError;
use dagnet_store::store::errors::ControlError;
use std::future::Future;
use std::time::Duration;
use tokio::time::Instant;
/// Report `result` until the server takes it, refuses it or the lease ends at `deadline`; `refusals` as counted, or `None` when the location stopped first.
pub async fn acknowledge_work(
    complete: impl AsyncFn() -> Result<bool, ClientError>,
    (deadline, mut refusals): (Instant, WorkRefusals),
    mut stopped: std::pin::Pin<&mut impl Future<Output = Result<(), ControlError>>>,
) -> Result<Option<WorkRefusals>, ControlError> {
    while Instant::now() < deadline {
        let completed = tokio::select! {
            result = stopped.as_mut() => { result?; return Ok(None); },
            () = tokio::time::sleep_until(deadline) => break,
            result = complete() => result,
        };
        refusals = count_work_answer(&completed, refusals)?;
        match completed {
            Ok(_) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    "Location work completed.\n",
                )]));
                return Ok(Some(refusals));
            }
            Err(error) if matches!(error.status(), Some(status) if status.is_client_error()) => {
                break;
            }
            Err(_) => {}
        }
        tokio::select! {
            result = stopped.as_mut() => { result?; return Ok(None); },
            () = tokio::time::sleep(Duration::from_secs(1)) => {},
        }
    }
    drop(write_output(&[(
        Stream::Stderr,
        "Location work acknowledgement expired; check the server result before retrying.\n",
    )]));
    Ok(Some(refusals))
}
