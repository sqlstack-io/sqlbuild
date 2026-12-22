//! Control roles are served before Python/package discovery, including what `admin` prints.

use crate::admin::main::deliver_admin_result::deliver_admin_result;
use crate::argv::main::flag::flag;
use crate::argv::main::text::text;

use crate::terminal::main::finish_lost_stdout::finish_lost_stdout;
use crate::terminal::main::write_output::write_output;

use crate::argv::models::{Namespace, Stream};
use crate::roles::constants::{ADMIN_COMMAND, SCHEDULER_COMMAND, SERVER_COMMAND};

use crate::admin::models::AdminDone;
use crate::roles::main::scheduler_runtime::scheduler_runtime;
use dagnet_store::store::errors::ControlError;
pub fn run_control_invocation<R: serde::Serialize, D: serde::Serialize>(
    namespace: &Namespace,
    openapi_document: impl FnOnce() -> D,
    migrate_store: impl FnOnce(&tokio::runtime::Runtime) -> i32,
    (run_control_action, work_rows): (
        impl AsyncFnOnce(&Namespace, &str) -> Result<Option<AdminDone<R>>, ControlError>,
        impl FnOnce(&R, chrono::DateTime<chrono::Utc>) -> Vec<Vec<String>>,
    ),
) -> Option<i32> {
    let command = text(namespace, "command")?;
    if !matches!(
        command.as_str(),
        SERVER_COMMAND | SCHEDULER_COMMAND | ADMIN_COMMAND
    ) {
        return None;
    }
    if flag(namespace, "control_openapi") {
        return Some(match serde_json::to_string(&openapi_document()) {
            Ok(document) => {
                let document = document + "\n";
                let lost = write_output(&[(Stream::Stdout, document.as_str())]);
                finish_lost_stdout(lost.as_ref(), 0)
            }
            Err(_) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    "Control API contract generation failed\n",
                )]));
                1
            }
        });
    }
    let migrate = text(namespace, "server_command").as_deref() == Some("migrate");
    if command == SERVER_COMMAND && !migrate {
        dagnet_process::allocator::main::limit_server_arenas::limit_server_arenas();
    }
    let runtime = match scheduler_runtime() {
        Ok(runtime) => runtime,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Control service failed to start: {error}\n"),
            )]));
            return Some(1);
        }
    };
    if migrate {
        return Some(migrate_store(&runtime));
    }
    let admin = command == ADMIN_COMMAND;
    let role = if admin { "administration" } else { "service" };
    let result = runtime.block_on(run_control_action(namespace, &command));
    Some(match result {
        Ok(Some(done)) => deliver_admin_result(&done, flag(namespace, "json"), work_rows),
        Ok(None) => {
            drop(write_output(&[(
                Stream::Stderr,
                "Control service stopped successfully\n",
            )]));
            0
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Control {role} failed: {error}\n"),
            )]));
            1
        }
    })
}
