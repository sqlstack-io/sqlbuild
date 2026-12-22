//! `sqb runs` and `sqb logs` read runs and their output from the control server, never the warehouse, Recall or the output store.

use std::io::Error;

use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::argv::main::text::text;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::republish_caller::environment_api_key;
use crate::native_commands::_helpers::run_reads::arguments::{
    RunScope, logs_request, run_scope, runs_request,
};
use crate::native_commands::_helpers::run_reads::render::{output_row, run_details, runs_table};
use crate::native_commands::constants::{LOGS_COMMAND, RUNS_COMMAND};
use crate::person_login::constants::LOGIN_HOST;
use crate::person_login::models::RunViews;
use dagnet_commands::argv::models::{Namespace, Stream};
use dagnet_commands::person_login::main::list_runs::list_runs;
use dagnet_commands::person_login::main::read_logs::read_logs;
use dagnet_commands::person_login::main::show_run::show_run;
use dagnet_commands::person_login::models::{LogsRequest, RunsFilter};
use sqlbuild_orchestration::releases::main::client_release::client_release;

/// The exit code of `sqb runs` or `sqb logs`; `None` for any other command.
pub(crate) fn run_reads_invocation(namespace: &Namespace) -> Option<i32> {
    let command = text(namespace, "command")?;
    if command != RUNS_COMMAND && command != LOGS_COMMAND {
        return None;
    }
    let json = flag(namespace, "json");
    let scope = match run_scope(namespace) {
        Ok(scope) => scope,
        Err(message) => return Some(misuse(&command, &message)),
    };
    let outcome = if command == RUNS_COMMAND {
        match runs_request(namespace) {
            Ok(request) => runs(&scope, request, json),
            Err(message) => return Some(misuse(&command, &message)),
        }
    } else {
        match logs_request(namespace) {
            Ok(request) => logs(&scope, &request, json),
            Err(message) => return Some(misuse(&command, &message)),
        }
    };
    Some(match outcome {
        Ok(()) => 0,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("sqb {command}: {error}\n"),
            )]));
            1
        }
    })
}

fn misuse(command: &str, message: &str) -> i32 {
    drop(write_output(&[(
        Stream::Stderr,
        &format!("sqb {command}: error: {message}\n"),
    )]));
    2
}

fn stdout(text: &str) -> Result<(), Error> {
    match write_output(&[(Stream::Stdout, text)]) {
        Some(_) => Err(Error::other("could not write to stdout")),
        None => Ok(()),
    }
}

fn runs(
    scope: &RunScope,
    (run_id, filter): (Option<uuid::Uuid>, RunsFilter),
    json: bool,
) -> Result<(), Error> {
    let key = environment_api_key()?;
    let server = (scope.server.as_str(), scope.ca.as_deref());
    let target = (scope.location, scope.target.as_str());
    match run_id {
        Some(run_id) => {
            let details = show_run::<RunViews>(
                (LOGIN_HOST, client_release()),
                (server, key.as_deref()),
                (target, run_id),
            )?;
            stdout(&if json {
                format!(
                    "{}\n",
                    serde_json::to_string(&details).map_err(Error::other)?
                )
            } else {
                run_details(&details)
            })
        }
        None => {
            let runs = list_runs::<RunViews>(
                (LOGIN_HOST, client_release()),
                (server, key.as_deref()),
                target,
                &filter,
            )?;
            stdout(&if json {
                format!("{}\n", serde_json::to_string(&runs).map_err(Error::other)?)
            } else {
                runs_table(&runs)
            })
        }
    }
}

fn logs(scope: &RunScope, request: &LogsRequest, json: bool) -> Result<(), Error> {
    let key = environment_api_key()?;
    read_logs::<RunViews>(
        (LOGIN_HOST, client_release()),
        ((scope.server.as_str(), scope.ca.as_deref()), key.as_deref()),
        ((scope.location, scope.target.as_str()), request),
        |row| {
            stdout(&if json {
                format!("{}\n", serde_json::to_string(row).map_err(Error::other)?)
            } else {
                output_row(row)
            })
        },
    )
}
