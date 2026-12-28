//! A location, never the control server, compiles an upload in its frozen environment.
use std::path::{Path, PathBuf};
use std::process::Stdio;

use dagnet_core::redaction::main::redact_error_text::redact_error_text;
use dagnet_store::store::errors::ControlError;
use serde_json::json;
use sqlbuild_orchestration::platform::models::{Checkout, LocationWorkClient};
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use uuid::Uuid;

use crate::native_commands::models::LocationServe;

pub(crate) fn frozen_command(interpreter: &Path, package: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(interpreter);
    command
        .args(["-I", "-B", "-c", crate::launcher::constants::FROZEN_ENTRY])
        .arg(package);
    command
}

async fn request<T: serde::de::DeserializeOwned>(
    mut command: Command,
    (location, target, server): (Uuid, &str, &str),
    input: serde_json::Value,
) -> Result<T, ControlError> {
    let mut child = command
        .args([
            "location",
            "runtime",
            "--location-id",
            &location.to_string(),
            "--target",
            target,
            "--server",
            server,
        ])
        .env_remove("SQLBUILD_LOCATION_TOKEN")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ControlError::Invalid("Checkout interpreter input unavailable".into()))?;
    stdin.write_all(format!("{input}\n").as_bytes()).await?;
    drop(stdin);
    let output = child.wait_with_output().await?;
    if !output.status.success() {
        return Err(ControlError::Invalid(
            redact_error_text(&String::from_utf8_lossy(&output.stderr))
                .chars()
                .take(4096)
                .collect(),
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| ControlError::Invalid(format!("Invalid checkout response: {error}")))
}

pub(crate) async fn prepare(
    script: &Path,
    scope: (Uuid, &str, &str),
    checkout: &Checkout,
) -> Result<(PathBuf, PathBuf, PathBuf), ControlError> {
    request(
        Command::new(script),
        scope,
        json!({"prepare_checkout": checkout}),
    )
    .await
}

pub(crate) async fn pin(
    options: &LocationServe,
    script: &Path,
    generation: i64,
    checkout: Option<&Checkout>,
) -> Result<LocationServe, ControlError> {
    let mut pinned = options.clone();
    let environment = if let Some(checkout) = checkout {
        let (project, python, package) = prepare(
            script,
            (options.location_id, &options.target, &options.server_url),
            checkout,
        )
        .await?;
        pinned.project_dir = project;
        Some((python, package))
    } else {
        None
    };
    pinned.checkout = Some((generation, environment));
    Ok(pinned)
}

async fn compile(
    options: &LocationServe,
    script: &Path,
    checkout: &Checkout,
    generation: i64,
) -> Result<(LocationServe, SnapshotInput), ControlError> {
    let pinned = pin(options, script, generation, Some(checkout)).await?;
    let mut command = super::execution::location_child(&pinned, script);
    command.env_clear();
    for key in ["PATH", "SYSTEMROOT", "TEMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let input: SnapshotInput = request(
        command,
        (options.location_id, &options.target, &options.server_url),
        json!({"compile_checkout":generation}),
    )
    .await?;
    if input.generation != generation
        || input.location_id != options.location_id
        || input.target != options.target
    {
        return Err(ControlError::Invalid(
            "Compiled checkout does not match the requested generation".into(),
        ));
    }
    Ok((pinned, input))
}

pub(crate) async fn next_upload(
    options: &LocationServe,
    script: &Path,
    client: &LocationWorkClient,
    generation: i64,
) -> Result<LocationServe, ControlError> {
    let target = &options.target;
    let mut clock = tokio::time::interval(std::time::Duration::from_secs(1));
    clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        clock.tick().await;
        let Some(checkout) = client
            .pending_checkout(target)
            .await
            .map_err(|error| ControlError::Invalid(error.to_string()))?
        else {
            continue;
        };
        let id = checkout.snapshot_id;
        eprintln!("Compiling uploaded checkout {id} for {target}...");
        let compiled = compile(options, script, &checkout, generation).await;
        let message;
        let outcome = match &compiled {
            Ok((_, input)) => Ok(input),
            Err(error) => {
                message = redact_error_text(&error.to_string());
                eprintln!("Checkout compilation failed: {message}");
                Err(message.as_str())
            }
        };
        client
            .complete_checkout(target, id, outcome)
            .await
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        if let Ok((pinned, _)) = compiled {
            eprintln!("Published checkout {id} as generation {generation}.");
            return Ok(pinned);
        }
    }
}
