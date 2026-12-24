//! Copy finished server runs' Recall into the target's own store on a timer, through a short-lived interpreter, so no store connection outlives a pass.

use std::path::Path;
use std::time::Duration;

use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::platform::constants::{
    RECALL_DELIVERY_REPLY_SECONDS, RECALL_DELIVERY_REQUEST,
};
use sqlbuild_orchestration::platform::models::LocationHealth;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StorePurpose};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::env_reload::reload_env_file;
use crate::native_commands::_helpers::location::execution::{
    open_location_runtime, report_location_health,
};
use crate::native_commands::constants::{
    METADATA_READER_CLOSE_SECONDS, RECALL_DELIVERY_FIRST_PASS, RECALL_DELIVERY_INTERVAL,
    RECALL_DELIVERY_MAX_SECONDS, RECALL_DELIVERY_REPLY_BYTES,
};
use crate::native_commands::models::{LocationCompiler, LocationServe};
use dagnet_commands::argv::models::Stream;

/// A pass soon after start, then one per interval; each pass's finding is reported as the target's health, and a pass that copied or failed says so on stderr.
pub(crate) async fn location_recall_deliveries(
    options: &LocationServe,
    script: &Path,
    (bearer, session_id): (&str, Uuid),
) -> Result<(), ControlError> {
    let (first, every) = options.recall_delivery_seconds.map_or(
        (RECALL_DELIVERY_FIRST_PASS, RECALL_DELIVERY_INTERVAL),
        |seconds| (Duration::from_secs(seconds), Duration::from_secs(seconds)),
    );
    let mut clock = tokio::time::interval_at(tokio::time::Instant::now() + first, every);
    clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        clock.tick().await;
        if !recall_wanted(options) {
            continue;
        }
        let health = match delivery_pass(options, script).await {
            Ok(Some(health)) => health,
            Ok(None) => continue,
            Err(reason) => LocationHealth::RecallDelivery {
                missing: 0,
                run_log_days: None,
                since: None,
                oldest_missing_at: None,
                delivered: 0,
                incomplete: 0,
                error: Some(reason),
            },
        };
        announce(&health);
        report_location_health(options, bearer, session_id, health).await;
    }
}

/// Settings that fail to resolve still get a pass, whose report says why.
fn recall_wanted(options: &LocationServe) -> bool {
    resolve_recall_settings(&SettingsRequest {
        project_dir: options.project_dir.clone(),
        selected_target: Some(options.target.clone()),
        purpose: StorePurpose::Record,
    })
    .map_or(true, |settings| settings.enabled)
}

/// One request to a fresh interpreter, which closes once it answers; `None` when the target records no Recall.
async fn delivery_pass(
    options: &LocationServe,
    script: &Path,
) -> Result<Option<LocationHealth>, String> {
    reload_env_file(options);
    let runtime = open_location_runtime(options, script, Vec::new())
        .map_err(|error| format!("the location interpreter did not start: {error}"))?;
    let (runtime, reply) = match tokio::time::timeout(
        Duration::from_secs(u64::from(RECALL_DELIVERY_REPLY_SECONDS)),
        exchange(runtime),
    )
    .await
    {
        Ok(exchanged) => exchanged,
        Err(_) => {
            return Err(format!("no reply within {RECALL_DELIVERY_REPLY_SECONDS} s"));
        }
    };
    close(runtime).await;
    reply
}

async fn exchange(
    mut runtime: LocationCompiler,
) -> (LocationCompiler, Result<Option<LocationHealth>, String>) {
    let result = async {
        let request = serde_json::json!({ RECALL_DELIVERY_REQUEST: {} }).to_string();
        runtime
            .stdin
            .write_all(format!("{request}\n").as_bytes())
            .await
            .map_err(|error| error.to_string())?;
        runtime
            .stdin
            .flush()
            .await
            .map_err(|error| error.to_string())?;
        let mut line = String::new();
        let read = (&mut runtime.stdout)
            .take(RECALL_DELIVERY_REPLY_BYTES)
            .read_line(&mut line)
            .await
            .map_err(|error| error.to_string())?;
        if read == 0 || !line.ends_with('\n') {
            return Err("the location interpreter exited before replying".to_owned());
        }
        let reply: serde_json::Value =
            serde_json::from_str(&line).map_err(|_| "invalid location reply".to_owned())?;
        serde_json::from_value(reply["health"].clone())
            .map_err(|_| "invalid location reply".to_owned())
    }
    .await;
    (runtime, result)
}

/// End of input lets the interpreter close its store connection; one that ignores it is killed.
async fn close(runtime: LocationCompiler) {
    let LocationCompiler {
        mut child, stdin, ..
    } = runtime;
    drop(stdin);
    if tokio::time::timeout(
        Duration::from_secs(METADATA_READER_CLOSE_SECONDS),
        child.wait(),
    )
    .await
    .is_err()
    {
        drop(child.kill().await);
    }
}

fn announce(health: &LocationHealth) {
    let LocationHealth::RecallDelivery {
        missing,
        delivered,
        error,
        ..
    } = health
    else {
        return;
    };
    let line = match error {
        Some(error) => format!(
            "Recall delivery stopped: {error}; {missing} finished-run invocations wait for the next pass.\n"
        ),
        None if *delivered > 0 => format!(
            "Recall delivery copied {delivered} finished-run invocations to the target's store; {missing} still missing.\n"
        ),
        None => return,
    };
    drop(write_output(&[(Stream::Stderr, &line)]));
}

/// The interval `SQLBUILD_RECALL_DELIVERY_SECONDS` sets between Recall delivery passes, if any: whole seconds from 1 up to the longest that still reads every daily slice.
pub(crate) fn recall_delivery_seconds(
    value: Result<String, std::env::VarError>,
) -> Result<Option<u64>, ControlError> {
    let invalid = || {
        ControlError::Invalid(format!(
            "SQLBUILD_RECALL_DELIVERY_SECONDS must be a whole number of seconds from 1 to \
             {RECALL_DELIVERY_MAX_SECONDS}; passes further apart skip runs when copying them to the \
             target's Recall store"
        ))
    };
    match value {
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(invalid()),
        Ok(text) => text
            .parse::<u64>()
            .map_err(|_| invalid())
            .and_then(|seconds| {
                (1..=RECALL_DELIVERY_MAX_SECONDS)
                    .contains(&seconds)
                    .then_some(Some(seconds))
                    .ok_or_else(invalid)
            }),
    }
}
