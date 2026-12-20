use std::process::ExitStatus;

pub fn exit_code(exit: ExitStatus) -> i64 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        i64::from(
            exit.code()
                .unwrap_or_else(|| 128 + exit.signal().unwrap_or(0)),
        )
    }
    #[cfg(not(unix))]
    i64::from(exit.code().unwrap_or(1))
}
