//! A location, never the control server, compiles an upload in its frozen environment.
use std::path::{Path, PathBuf};
use std::process::Stdio;

use dagnet_commands::argv::models::Stream;
use dagnet_commands::terminal::main::write_output::write_output;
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
    pinned.checkout = Some(crate::native_commands::models::PinnedCheckout {
        generation,
        environment,
        state_dir: options.project_dir.clone(),
        locations: Vec::new(),
        calendar_snapshot: None,
    });
    Ok(pinned)
}

pub(crate) async fn compile(
    options: &LocationServe,
    script: &Path,
    checkout: &Checkout,
    generation: i64,
) -> Result<(LocationServe, SnapshotInput), ControlError> {
    let mut pinned = pin(options, script, generation, Some(checkout)).await?;
    let mut command = super::execution::location_child(&pinned, script);
    command.env_clear().env(
        sqlbuild_core::process_environment::constants::PROJECT_STATE_DIR_VARIABLE,
        &options.project_dir,
    );
    for key in ["PATH", "SYSTEMROOT", "TEMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let (mut input, locations): (
        SnapshotInput,
        Vec<sqlbuild_orchestration::warehouse_metadata::models::WarehouseStateLocation>,
    ) = request(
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
    if let Some(active) = pinned.checkout.as_mut() {
        active.locations = locations;
        active.calendar_snapshot = input
            .documents
            .contains_key("calendar_renewals")
            .then_some(checkout.snapshot_id);
    }
    input.git_revision = checkout.source.commit.clone();
    input.git_dirty = checkout.source.dirty;
    input.git_author = None;
    Ok((pinned, input))
}

/// A lost completion reply may already have promoted the checkout. Reconcile before retrying.
async fn complete(
    client: &LocationWorkClient,
    target: &str,
    id: Uuid,
    outcome: Result<&SnapshotInput, &str>,
) -> Result<bool, ControlError> {
    let mut rejection = outcome.err().map(str::to_owned);
    let started = std::time::Instant::now();
    loop {
        let result = rejection.as_deref().map_or(outcome, Err);
        let error = match client.complete_checkout(target, id, result).await {
            Ok(()) => return Ok(rejection.is_none()),
            Err(error) => error,
        };
        if error
            .status()
            .is_some_and(|status| matches!(status.as_u16(), 401 | 403))
        {
            return Err(ControlError::Invalid(error.to_string()));
        }
        let message = redact_error_text(&error.to_string());
        drop(write_output(&[(
            Stream::Stderr,
            &format!("Checking publication {id} after a failed response: {message}\n"),
        )]));
        if rejection.is_none()
            && (!error.retryable()
                || started.elapsed() >= crate::native_commands::constants::CHECKOUT_RETRY_WINDOW)
        {
            rejection = Some(message);
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        if let Ok(pending) = client.pending_checkout(target).await
            && pending.is_none_or(|checkout| checkout.snapshot_id != id)
            && let Ok(active) = client.active_checkout(target).await
        {
            return Ok(active.is_some_and(|(record, _, _)| record.snapshot_id == id));
        }
    }
}

/// Promotes the next upload as `generation`, setting `publishing` until the server rejects it.
pub(crate) async fn next_upload(
    options: &LocationServe,
    script: &Path,
    client: &LocationWorkClient,
    (generation, publishing): (i64, &std::cell::Cell<bool>),
) -> Result<LocationServe, ControlError> {
    let target = &options.target;
    let mut clock = tokio::time::interval(std::time::Duration::from_secs(1));
    clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        clock.tick().await;
        let checkout = match client.pending_checkout(target).await {
            Ok(Some(checkout)) => checkout,
            Ok(None) => continue,
            Err(error)
                if error
                    .status()
                    .is_some_and(|status| matches!(status.as_u16(), 401 | 403)) =>
            {
                return Err(ControlError::Invalid(error.to_string()));
            }
            Err(_) => continue,
        };
        let id = checkout.snapshot_id;
        publishing.set(true);
        drop(write_output(&[(
            Stream::Stderr,
            &format!("Compiling uploaded checkout {id} for {target}...\n"),
        )]));
        let compiled = compile(options, script, &checkout, generation).await;
        let message;
        let outcome = match &compiled {
            Ok((_, input)) => Ok(input),
            Err(error) => {
                message = redact_error_text(&error.to_string());
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!("Checkout compilation failed: {message}\n"),
                )]));
                Err(message.as_str())
            }
        };
        if complete(client, target, id, outcome).await?
            && let Ok((pinned, _)) = compiled
        {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Published checkout {id} as generation {generation}.\n"),
            )]));
            return Ok(pinned);
        }
        publishing.set(false);
    }
}
