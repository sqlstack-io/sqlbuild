use std::io;
/// The system's description of an I/O failure, without Rust's `(os error N)` suffix.
pub fn error_description(error: &io::Error) -> String {
    let described: String = error.to_string();
    match error.raw_os_error() {
        Some(errno) => described
            .strip_suffix(&format!(" (os error {errno})"))
            .unwrap_or(&described)
            .to_owned(),
        None => described,
    }
}
