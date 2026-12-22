use crate::argv::models::Stream;
use crate::location::main::refuse_rejected_sign_in::refuse_rejected_sign_in;
use crate::terminal::main::write_output::write_output;
use dagnet_server::platform::main::publication::next_remote_generation::next_remote_generation;
use dagnet_store::store::errors::ControlError;
/// Reconcile from the server after restarts or lost acknowledgements; a transient outage is its error text, and retries.
pub async fn location_generation(
    server: (&str, &str, dagnet_api::api::models::ClientRelease),
    location_id: uuid::Uuid,
    target: &str,
) -> Result<Result<i64, String>, ControlError> {
    match next_remote_generation(server, location_id, target).await {
        Ok(generation) => Ok(Ok(generation)),
        Err(error) => {
            refuse_rejected_sign_in(&error)?;
            drop(write_output(&[(
                Stream::Stderr,
                &format!(
                    "Location generation lookup failed; retaining last good snapshot and retrying: {error}\n"
                ),
            )]));
            Ok(Err(error.to_string()))
        }
    }
}
