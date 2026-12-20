use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::launcher::main::beside::beside;
use crate::launcher::main::hand_off::hand_off;
use crate::launcher::main::process_exit::process_exit;

/// Forward this invocation to the host binary installed beside the alias.
pub fn forward(alias: &str, target: &str, package: &str) -> ExitCode {
    let program: PathBuf = std::env::current_exe().unwrap_or_default();
    let name = format!("{target}{}", std::env::consts::EXE_SUFFIX);
    let Some(program_path) = beside(&program, &name) else {
        let _ = writeln!(
            std::io::stderr(),
            "{alias}: cannot find {name} beside {}; reinstall {package}",
            program.display()
        );
        return ExitCode::FAILURE;
    };
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    match hand_off(&program_path, &arguments, &[]) {
        Ok(Some(code)) => process_exit(code),
        Ok(None) => ExitCode::FAILURE,
        Err(error) => {
            let _ = writeln!(
                std::io::stderr(),
                "{alias}: cannot start {}: {error}",
                program_path.display()
            );
            ExitCode::FAILURE
        }
    }
}
