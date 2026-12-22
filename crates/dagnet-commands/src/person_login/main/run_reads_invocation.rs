//! `runs` and `logs` read runs and their output from the control server, never the warehouse, Recall or the output store.
use crate::person_login::_helpers::reads::output::{logs, misuse, runs};

use crate::argv::main::flag::flag;
use crate::argv::main::text::text;

use crate::terminal::main::write_output::write_output;

use crate::argv::models::{Namespace, Stream};
use crate::person_login::_helpers::reads::arguments::{logs_request, run_scope, runs_request};
use crate::person_login::constants::{LOGS_COMMAND, RUNS_COMMAND};
use crate::person_login::models::LoginHost;
use crate::person_login::types::RunViews;
use dagnet_api::api::models::ClientRelease;

/// The exit code of `runs` or `logs`; `None` for any other command.
pub fn run_reads_invocation<V: RunViews>(
    host: (LoginHost, ClientRelease),
    namespace: &Namespace,
) -> Option<i32> {
    let program = host.0.program;
    let command = text(namespace, "command")?;
    if command != RUNS_COMMAND && command != LOGS_COMMAND {
        return None;
    }
    let json = flag(namespace, "json");
    let scope = match run_scope(namespace) {
        Ok(scope) => scope,
        Err(message) => return Some(misuse(program, &command, &message)),
    };
    let outcome = if command == RUNS_COMMAND {
        match runs_request(program, namespace) {
            Ok(request) => runs::<V>(host, &scope, request, json),
            Err(message) => return Some(misuse(program, &command, &message)),
        }
    } else {
        match logs_request(program, namespace) {
            Ok(request) => logs::<V>(host, &scope, &request, json),
            Err(message) => return Some(misuse(program, &command, &message)),
        }
    };
    Some(match outcome {
        Ok(()) => 0,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("{program} {command}: {error}\n"),
            )]));
            1
        }
    })
}
