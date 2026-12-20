//! Write one line to SQLBuild's server log, standard error.

/// Write `line` to the server log, where tests read back the lines their own task wrote.
pub(crate) fn log_server_line(line: &str) {
    eprintln!("{line}");
    #[cfg(test)]
    crate::health::tests::helpers::note_server_log(line);
}
