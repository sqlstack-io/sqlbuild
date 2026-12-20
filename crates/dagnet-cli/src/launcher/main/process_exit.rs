use std::process::ExitCode;

/// End the process with `code`; a code beyond one byte ends it directly.
pub fn process_exit(code: i32) -> ExitCode {
    match u8::try_from(code) {
        Ok(code) => ExitCode::from(code),
        Err(_) => std::process::exit(code),
    }
}
