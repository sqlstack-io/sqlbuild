//! A requested preview runs `sqb preview --json` in a child process, which reads the warehouse but never writes it.

use std::future::Future;
use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};
use sqlbuild_orchestration::platform::constants::PLAN_DOCUMENT_BYTES;
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::io::AsyncReadExt;

use crate::native_commands::_helpers::location::execution::location_child;
use crate::native_commands::models::LocationServe;

/// The child's `sqb preview --json` document, or an error document when it printed none or one the server would refuse as too large; `None` when `stopped` first.
pub(crate) async fn run_location_preview(
    (options, script): (&LocationServe, &Path),
    (model, limit, defer_to): (&str, u32, Option<&str>),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<Value>, ControlError> {
    let mut command = location_child(options, script);
    command.args(["preview", model, "--target", &options.target, "--json"]);
    command.args(["--limit", &limit.to_string()]);
    if let Some(target) = defer_to {
        command.args(["--defer-to", target]);
    }
    let mut child = command.stdout(Stdio::piped()).spawn()?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| ControlError::Invalid("location preview output is unavailable".into()))?;
    let mut output: Vec<u8> = Vec::new();
    tokio::pin!(stopped);
    let status = tokio::select! {
        result = &mut stopped => {
            child.kill().await?;
            result?;
            return Ok(None);
        },
        result = async { tokio::try_join!(child.wait(), stdout.read_to_end(&mut output)) } => result?.0,
    };
    let printed: Option<Value> = match serde_json::from_slice::<Value>(&output) {
        Ok(document) if document.is_object() && output.len() <= PLAN_DOCUMENT_BYTES => {
            Some(document)
        }
        Ok(_) | Err(_) => None,
    };
    Ok(Some(printed.unwrap_or_else(|| {
        let message: String = if output.len() > PLAN_DOCUMENT_BYTES {
            format!("the preview's rows are over {PLAN_DOCUMENT_BYTES} bytes; preview fewer rows")
        } else {
            format!("the location's preview printed no result (exit status {status})")
        };
        json!({
            "model": model,
            "target": options.target,
            "limit": limit,
            "error": {"code": null, "message": message, "help": "see the location's log for the error"},
        })
    })))
}
