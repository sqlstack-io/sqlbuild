use dagnet_api::api::errors::ClientError;
use dagnet_store::store::errors::ControlError;
/// A misconfigured or rejected sign-in stops the location instead of being retried.
pub fn refuse_rejected_sign_in(error: &ClientError) -> Result<(), ControlError> {
    if matches!(error, ClientError::Configuration(_))
        || matches!(error, ClientError::Rejected(status) if matches!(status.as_u16(), 401 | 403))
    {
        return Err(ControlError::Invalid(error.to_string()));
    }
    Ok(())
}
