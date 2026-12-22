//! `server migrate`: plan and apply the control store's numbered migrations.
use crate::roles::_helpers::migration::store_migration;

use crate::argv::main::flag::flag;
use dagnet_store::migrations::models::StorePlan;
use dagnet_store::store::errors::ControlError;

use crate::terminal::main::finish_lost_stdout::finish_lost_stdout;
use crate::terminal::main::write_output::write_output;

use crate::roles::constants::OPENING_STORE;

use crate::argv::models::{Namespace, Stream};

/// Run `server migrate` on `runtime` and return its exit code.
pub fn run_store_migration(
    namespace: &Namespace,
    runtime: &tokio::runtime::Runtime,
    url: impl FnOnce() -> Result<String, ControlError>,
    apply: impl AsyncFnOnce(&str, bool) -> Result<StorePlan, ControlError>,
) -> i32 {
    drop(write_output(&[(Stream::Stderr, OPENING_STORE)]));
    match runtime.block_on(store_migration(
        url,
        apply,
        flag(namespace, "control_dry_run"),
    )) {
        Ok(report) => {
            let lost = write_output(&[(Stream::Stdout, &report)]);
            let exit_code = finish_lost_stdout(lost.as_ref(), 0);
            if exit_code == 0 {
                drop(write_output(&[(
                    Stream::Stderr,
                    "Control store migration completed successfully\n",
                )]));
            }
            exit_code
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Control store migration failed: {error}\n"),
            )]));
            1
        }
    }
}
