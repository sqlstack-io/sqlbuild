//! The `sqb` executable's whole process.

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;
use std::time::{Instant, SystemTime};

use sqlbuild_orchestration::releases::main::set_release_version::set_release_version;

use crate::launcher::_helpers::dispatch::launch;
use crate::launcher::main::install_native_build_identity::install_native_build_identity;
use dagnet_cli::launcher::main::process_exit::process_exit;

/// Run this process's invocation; an exit code beyond one byte ends the process directly.
pub fn run_launcher() -> ExitCode {
    set_release_version(env!("CARGO_PKG_VERSION"));
    if let Err(error) = install_native_build_identity() {
        let _ = writeln!(std::io::stderr(), "sqb: {error}");
        return ExitCode::FAILURE;
    }
    let started = (Instant::now(), SystemTime::now());
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    process_exit(launch(arguments, started))
}
