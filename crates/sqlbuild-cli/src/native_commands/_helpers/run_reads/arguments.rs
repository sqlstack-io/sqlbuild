//! What `sqb runs` and `sqb logs` were asked: the server and location target, and the runs or output to read.

use std::path::PathBuf;

use dagnet_server::groups::models::RunStatus;
use dagnet_server::run_output::models::OutputStream;
use uuid::Uuid;

use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::argv::main::text::text;

use dagnet_commands::argv::models::{Namespace, Value};
use dagnet_commands::person_login::models::{LogsRequest, RunsFilter};

/// The server, its extra CA, and the location target every run read names.
pub(crate) struct RunScope {
    pub(crate) server: String,
    pub(crate) ca: Option<PathBuf>,
    pub(crate) location: Uuid,
    pub(crate) target: String,
}

pub(crate) fn run_scope(namespace: &Namespace) -> Result<RunScope, String> {
    let location = text(namespace, "person_location")
        .unwrap_or_default()
        .parse()
        .map_err(|_| "--location-id must be a UUID")?;
    let target = text(namespace, "target").unwrap_or_default();
    if target.trim().is_empty() {
        return Err("--target must not be blank".into());
    }
    Ok(RunScope {
        server: text(namespace, "login_server").unwrap_or_default(),
        ca: text(namespace, "login_ca").map(PathBuf::from),
        location,
        target,
    })
}

/// A positive whole number option, or `default` when it was not given.
fn positive(
    namespace: &Namespace,
    (name, option): (&str, &str),
    default: u32,
) -> Result<u32, String> {
    match namespace.get(name) {
        Some(Value::Int(number)) => match number.parse::<u32>() {
            Ok(number) if number > 0 => Ok(number),
            _ => Err(format!("{option} must be a positive whole number")),
        },
        _ => Ok(default),
    }
}

/// A run ID as given, refused unless it is a full UUID.
fn run_id(given: Option<String>, missing: &str) -> Result<Uuid, String> {
    let given = given.ok_or_else(|| missing.to_owned())?;
    given
        .parse()
        .map_err(|_| format!("{given} is not a full run ID; copy it from sqb runs"))
}

/// `Some(run_id)` for `sqb runs show`, `None` with the filter for a listing.
pub(crate) fn runs_request(namespace: &Namespace) -> Result<(Option<Uuid>, RunsFilter), String> {
    let status: Option<RunStatus> = text(namespace, "runs_status")
        .map(|status| serde_json::from_value(serde_json::Value::String(status)))
        .transpose()
        .map_err(|_| "--status is not a run status")?;
    let filter = RunsFilter {
        status,
        job: text(namespace, "runs_job"),
        limit: usize::try_from(positive(namespace, ("runs_limit", "--limit"), 20)?)
            .unwrap_or(usize::MAX),
    };
    let given = text(namespace, "runs_run_id");
    match text(namespace, "runs_action").as_deref() {
        Some("show") => Ok((
            Some(run_id(
                given,
                "runs show needs a run ID, for example sqb runs show <run-id>",
            )?),
            filter,
        )),
        _ if given.is_some() => Err("a run ID goes with show: sqb runs show <run-id>".into()),
        _ => Ok((None, filter)),
    }
}

pub(crate) fn logs_request(namespace: &Namespace) -> Result<LogsRequest, String> {
    let stream: Option<OutputStream> = text(namespace, "logs_stream")
        .map(|stream| serde_json::from_value(serde_json::Value::String(stream)))
        .transpose()
        .map_err(|_| "--stream must be stdout or stderr")?;
    Ok(LogsRequest {
        run_id: run_id(text(namespace, "logs_run_id"), "logs needs a run ID")?,
        node: text(namespace, "logs_node"),
        stream,
        tail: positive(namespace, ("logs_tail", "--tail"), 200)?,
        follow: flag(namespace, "logs_follow"),
    })
}
