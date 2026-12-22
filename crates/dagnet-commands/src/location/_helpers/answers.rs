use crate::argv::models::Stream;
use crate::location::main::refuse_rejected_sign_in::refuse_rejected_sign_in;
use crate::location::models::WorkRefusals;
use crate::terminal::main::write_output::write_output;
use dagnet_api::api::errors::ClientError;
use dagnet_store::store::errors::ControlError;
use tokio::time::Instant;
/// A failed work request: a rejected sign-in stops the location; anything else is retried, and logged when its reason differs from the last one logged.
fn work_error(error: &ClientError, refusals: &mut WorkRefusals) -> Result<(), ControlError> {
    refuse_rejected_sign_in(error)?;
    if refusals.failed(&refusal_reason(error), Instant::now()) {
        drop(write_output(&[(
            Stream::Stderr,
            &format!("Location work request failed: {error}\n"),
        )]));
    }
    Ok(())
}

/// A work request the server answered: logs that requests work again after a streak of failures.
fn work_accepted(refusals: &mut WorkRefusals) {
    if let Some(lasted) = refusals.accepted(Instant::now()) {
        drop(write_output(&[(
            Stream::Stderr,
            &format!(
                "Location work requests accepted again after {} s.\n",
                lasted.as_secs()
            ),
        )]));
    }
}

/// `refusals` after a work request's answer, logging a new reason for failing or the end of a streak of failures; a rejected sign-in stops the location.
pub(crate) fn count_work_answer<T>(
    answer: &Result<T, ClientError>,
    mut refusals: WorkRefusals,
) -> Result<WorkRefusals, ControlError> {
    match answer {
        Ok(_) => work_accepted(&mut refusals),
        Err(error) => work_error(error, &mut refusals)?,
    }
    Ok(refusals)
}

/// What makes two failures the same: the error without the request ID that differs on every refusal.
fn refusal_reason(error: &ClientError) -> String {
    match error {
        ClientError::Refused {
            status,
            reason,
            code,
            field,
            ..
        } => format!("{status} {code:?} {field:?} {reason}"),
        other => other.to_string(),
    }
}
