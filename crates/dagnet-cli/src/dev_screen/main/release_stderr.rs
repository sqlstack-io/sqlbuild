use std::fs::File;

/// Point stderr back at the terminal.
pub fn release_stderr(terminal: &File) {
    #[cfg(not(unix))]
    let _ = terminal;
    #[cfg(unix)]
    let _ = rustix::stdio::dup2_stderr(terminal);
}
