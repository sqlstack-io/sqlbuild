use crate::argv::models::{Namespace, Stream};
use crate::dev_screen::types::DevScreenParts;
use crate::dev_session::_helpers::session::run_dev;
use crate::dev_session::constants::{RUNTIME_SHUTDOWN, START_FAILURE_STATUS};
use crate::dev_session::types::DevSetup;
use crate::roles::main::scheduler_runtime::scheduler_runtime;
use crate::terminal::main::write_output::write_output;
use dagnet_cli::dev_stop::models::{DevEnd, StopSwitch};
use std::path::PathBuf;
/// `dev`: its own result line and exit status; leftover tasks get a moment, never a hang.
pub fn run_development<F: Future<Output = DevEnd>>(
    namespace: &Namespace,
    (program, stop): (&str, &'static StopSwitch),
    setup: DevSetup,
    start_roles: impl FnOnce((PathBuf, String), DevScreenParts) -> F,
) -> i32 {
    let runtime = match scheduler_runtime() {
        Ok(runtime) => runtime,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("\u{2717} {program} dev did not start  {error}\n"),
            )]));
            return START_FAILURE_STATUS;
        }
    };
    let status = runtime.block_on(run_dev(namespace, (program, stop), setup, start_roles));
    runtime.shutdown_timeout(RUNTIME_SHUTDOWN);
    status
}
