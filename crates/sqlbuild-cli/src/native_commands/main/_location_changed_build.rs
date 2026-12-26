//! After each publish and each completed sync the location plans the web UI's "Build what changed" with the plan page's own path, from the synced copy, and reports what it runs.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::node_states::constants::MAX_FAILING_REASON_CHARS;
use sqlbuild_orchestration::node_states::models::ChangedBuildReport;
use sqlbuild_orchestration::platform::models::LocationWorkClient;
use sqlbuild_orchestration::runs::models::RunCommand;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::native_commands::_helpers::command::paths::location_files;
use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::changed_build::{
    changed_build_nodes, changed_build_settings, model_errors,
};
use crate::native_commands::_helpers::location::plan_reuse::keep_plan;
use crate::native_commands::main::_location_plan::plan_location;
use crate::native_commands::models::{LocationRuntimeRequest, LocationServe, LocationWatch};
use dagnet_commands::argv::models::Stream;

/// Plan and report; whether the server took the count, or `None` when stopped first.
pub(super) async fn report_changed_build(
    (options, runtime, watch): (
        &LocationServe,
        &mpsc::Sender<LocationRuntimeRequest>,
        &LocationWatch,
    ),
    (client, session_id, generation): (&LocationWorkClient, Uuid, i64),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<bool>, ControlError> {
    let published = || {
        location_files(
            &options.project_dir,
            &watch.rules,
            (&watch.local_files, &watch.output_folders),
        ) == watch.observed.0
    };
    let report = |message: &str| drop(write_output(&[(Stream::Stderr, message)]));
    if !published() {
        return Ok(Some(false));
    }
    let settings = match changed_build_settings() {
        Ok(settings) => settings,
        Err(error) => {
            report(&format!("Could not plan what changed: {error}\n"));
            return Ok(Some(
                report_failed_plan(
                    (options, client),
                    (session_id, generation),
                    &error.to_string(),
                )
                .await,
            ));
        }
    };
    report("Planning what changed from the synced warehouse copy...\n");
    let Some(((document, diffs), keep)) = plan_location(
        (options, runtime),
        (
            ((&BTreeSet::new(), &BTreeMap::new()), &[]),
            (&settings, &BTreeSet::new()),
            (false, RunCommand::Build, false),
        ),
        ((client, session_id, generation), None),
        stopped,
    )
    .await?
    else {
        return Ok(None);
    };
    if !published() {
        report("Project files changed while planning what changed; not reported.\n");
        return Ok(Some(false));
    }
    keep_plan(keep, (&document, &diffs));
    if let Some(reason) = document["error"]["message"].as_str() {
        report(&format!("Could not plan what changed: {reason}\n"));
        let reported =
            report_failed_plan((options, client), (session_id, generation), reason).await;
        return Ok(Some(
            reported && document["error"]["code"].as_str() != Some("plan_failed"),
        ));
    }
    let nodes = match changed_build_nodes(&document) {
        Ok(nodes) => nodes,
        Err(error) => {
            report(&format!("Could not plan what changed: {error}\n"));
            return Ok(Some(
                report_failed_plan(
                    (options, client),
                    (session_id, generation),
                    &error.to_string(),
                )
                .await,
            ));
        }
    };
    let counts = format!(
        "{} never built, {} loads, {} Python, {} changed, {} downstream",
        nodes.never_built.len(),
        nodes.loads.len(),
        nodes.python_assets.len(),
        nodes.changed.len(),
        nodes.downstream.len()
    );
    let failing: Option<String> = model_errors(&document);
    if let Some(reason) = &failing {
        report(&format!("Planned what changed with errors: {reason}\n"));
    }
    let request = ChangedBuildReport {
        session_id,
        generation,
        never_built: nodes.never_built,
        loads: nodes.loads,
        python_assets: nodes.python_assets,
        changed: nodes.changed,
        downstream: nodes.downstream,
        failing: failing.map(|reason| reason.chars().take(MAX_FAILING_REASON_CHARS).collect()),
    };
    Ok(Some(
        match client.report_changed_build(&options.target, &request).await {
            Ok(_) => {
                report(&format!("Planned what changed: {counts}.\n"));
                true
            }
            Err(error) => {
                report(&format!("Reporting what changed failed: {error}\n"));
                false
            }
        },
    ))
}

/// Tell the server the plan failed and why, so its health and pages show it; whether the server took it.
async fn report_failed_plan(
    (options, client): (&LocationServe, &LocationWorkClient),
    (session_id, generation): (Uuid, i64),
    reason: &str,
) -> bool {
    let request = ChangedBuildReport {
        session_id,
        generation,
        never_built: Vec::new(),
        loads: Vec::new(),
        python_assets: Vec::new(),
        changed: Vec::new(),
        downstream: Vec::new(),
        failing: Some(reason.chars().take(MAX_FAILING_REASON_CHARS).collect()),
    };
    match client.report_changed_build(&options.target, &request).await {
        Ok(_) => true,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Reporting the failed plan failed: {error}\n"),
            )]));
            false
        }
    }
}
