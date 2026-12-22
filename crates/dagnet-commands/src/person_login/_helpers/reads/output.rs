use std::io::Error;

use crate::terminal::main::write_output::write_output;

use crate::argv::models::Stream;
use crate::person_login::_helpers::reads::list_runs::list_runs;
use crate::person_login::_helpers::reads::read_logs::read_logs;
use crate::person_login::_helpers::reads::show_run::show_run;
use crate::person_login::main::environment_api_key::environment_api_key;
use crate::person_login::models::{LoginHost, RunScope};
use crate::person_login::models::{LogsRequest, RunsFilter};
use crate::person_login::types::RunViews;
use dagnet_api::api::models::ClientRelease;
use dagnet_server::run_output::models::OutputRow;

pub(crate) fn misuse(program: &str, command: &str, message: &str) -> i32 {
    drop(write_output(&[(
        Stream::Stderr,
        &format!("{program} {command}: error: {message}\n"),
    )]));
    2
}

fn stdout(text: &str) -> Result<(), Error> {
    match write_output(&[(Stream::Stdout, text)]) {
        Some(_) => Err(Error::other("could not write to stdout")),
        None => Ok(()),
    }
}

pub(crate) fn runs<V: RunViews>(
    host: (LoginHost, ClientRelease),
    scope: &RunScope,
    (run_id, filter): (Option<uuid::Uuid>, RunsFilter),
    json: bool,
) -> Result<(), Error> {
    let key = environment_api_key(host.0.key_env)?;
    let server = (scope.server.as_str(), scope.ca.as_deref());
    let target = (scope.location, scope.target.as_str());
    match run_id {
        Some(run_id) => {
            let details = show_run::<V>(host, (server, key.as_deref()), (target, run_id))?;
            stdout(&if json {
                format!(
                    "{}\n",
                    serde_json::to_string(&details).map_err(Error::other)?
                )
            } else {
                super::render::run_details::<V>(host.0.program, &details)
            })
        }
        None => {
            let runs = list_runs::<V>(host, (server, key.as_deref()), target, &filter)?;
            stdout(&if json {
                format!("{}\n", serde_json::to_string(&runs).map_err(Error::other)?)
            } else {
                super::render::runs_table::<V>(&runs)
            })
        }
    }
}

pub(crate) fn logs<V: RunViews>(
    host: (LoginHost, ClientRelease),
    scope: &RunScope,
    request: &LogsRequest,
    json: bool,
) -> Result<(), Error> {
    let key = environment_api_key(host.0.key_env)?;
    read_logs::<V>(
        host,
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

/// An output row as printed, a folded row as its sample and how many lines it stands for.
fn output_row(row: &OutputRow) -> String {
    match row {
        OutputRow::Line { line } => format!("{}\n", line.text),
        OutputRow::Similar { count, sample, .. } => {
            format!("{}  ({count} similar lines)\n", sample.text)
        }
    }
}
