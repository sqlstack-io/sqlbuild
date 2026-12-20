use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// Replace this process on Unix, or let the child handle console events and return its status.
pub fn hand_off(
    target: &Path,
    arguments: &[OsString],
    environment: &[(OsString, Option<OsString>)],
) -> std::io::Result<Option<i32>> {
    let mut command = Command::new(target);
    for (name, value) in environment {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command.args(arguments);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec())
    }
    #[cfg(not(unix))]
    {
        let _ = ctrlc::set_handler(|| {});
        command.status().map(|status| status.code())
    }
}
