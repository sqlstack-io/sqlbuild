//! Copy finished server runs' Recall into the target's own store on DagNet's timer, each pass through a short-lived interpreter, so no store connection outlives a pass.

use std::path::Path;
use std::time::Duration;

use dagnet_server::recall_delivery::constants::RECALL_DELIVERY_REPLY_SECONDS;
use dagnet_server::recall_delivery::models::RecallDeliveryReport;
use dagnet_server::recall_delivery::types::RecallDeliveryLocation;
use sqlbuild_orchestration::platform::constants::RECALL_DELIVERY_REQUEST;
use sqlbuild_orchestration::platform::models::LocationHealth;
use sqlbuild_recall::settings::main::resolve_recall_settings::resolve_recall_settings;
use sqlbuild_recall::settings::models::{SettingsRequest, StorePurpose};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::env_reload::reload_env_file;
use crate::native_commands::_helpers::location::execution::{
    open_location_runtime, report_location_health,
};
use crate::native_commands::constants::{
    METADATA_READER_CLOSE_SECONDS, RECALL_DELIVERY_REPLY_BYTES,
};
use crate::native_commands::models::{LocationCompiler, LocationServe, RecallDeliveries};
use dagnet_commands::argv::models::Stream;

impl RecallDeliveryLocation for RecallDeliveries<'_> {
    /// A target whose settings fail to resolve still gets a pass, whose report says why.
    async fn pass(&mut self) -> Option<Result<RecallDeliveryReport, String>> {
        if !recall_wanted(self.options) {
            return None;
        }
        delivery_pass(self.options, self.script).await.transpose()
    }

    async fn report(&mut self, report: RecallDeliveryReport) {
        let health = LocationHealth::RecallDelivery {
            missing: report.missing,
            run_log_days: report.run_log_days,
            since: report.since,
            oldest_missing_at: report.oldest_missing_at,
            delivered: report.delivered,
            incomplete: report.incomplete,
            error: report.error,
        };
        report_location_health(self.options, self.bearer, self.session_id, health).await;
    }

    fn say(&self, line: &str) {
        drop(write_output(&[(Stream::Stderr, line)]));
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
) -> Result<Option<RecallDeliveryReport>, String> {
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
) -> (
    LocationCompiler,
    Result<Option<RecallDeliveryReport>, String>,
) {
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
