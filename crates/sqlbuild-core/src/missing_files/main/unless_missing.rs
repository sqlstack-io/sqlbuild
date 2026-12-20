//! A filesystem result with a missing path read as the empty value.

/// `result`, with `NotFound` read as `T::default()`: no text to read, nothing to remove.
pub fn unless_missing<T: Default>(result: std::io::Result<T>) -> std::io::Result<T> {
    match result {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        other => other,
    }
}
