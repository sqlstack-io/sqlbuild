use dagnet_store::store::errors::ControlError;
/// What a row that doesn't decode says went wrong, for its marker or failure reason.
pub fn decode_failure(error: ControlError) -> String {
    match error {
        ControlError::Invalid(message) => message,
        other => other.to_string(),
    }
}
