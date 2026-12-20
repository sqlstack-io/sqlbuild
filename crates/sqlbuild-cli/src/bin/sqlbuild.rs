//! Forward the long command name to the adjacent short command.

use std::process::ExitCode;

use dagnet_cli::launcher::main::forward::forward;

fn main() -> ExitCode {
    forward("sqlbuild", "sqb", "sqlbuild-cli")
}
