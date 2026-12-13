//! One task owns a warm interpreter; cancelled requests and source restarts always reap it.

use std::path::Path;

use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_orchestration::platform::constants::{PLAN_PROGRESS_KEY, PUBLISH_PROGRESS_KEY};
use sqlbuild_orchestration::platform::models::LocationHealth;
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::native_commands::_helpers::location::compiler_discovery::{
    check_discovered, discovered, sleep_until,
};
use crate::native_commands::_helpers::location::compiler_restart::restarted_for_changes;
use crate::native_commands::_helpers::location::discovery_state::LocationDiscovery;
use crate::native_commands::_helpers::location::execution::exchange_reply;
use crate::native_commands::_helpers::location::execution::{
    open_location_runtime, report_location_health, stop_location_runtime,
};
use crate::native_commands::_helpers::location::health::{report_compiler_sinks, sink_due};
use crate::native_commands::models::{
    LocationCompileRequest, LocationCompiler, LocationLoad, LocationPlanRequest,
    LocationRuntimeRequest, LocationServe,
};
use crate::native_commands::types::DiscoveryControls;

pub(crate) async fn run_location_compiler(
    options: &LocationServe,
    script: &Path,
    mut requests: mpsc::Receiver<LocationRuntimeRequest>,
    controls: DiscoveryControls<'_>,
) -> Result<(), ControlError> {
    let mut compiler: Option<LocationCompiler> = None;
    let mut sources: Vec<PathStamp> = Vec::new();
    let mut discovery: LocationDiscovery = LocationDiscovery::default();
    let result = async {
        loop {
            let due: Option<Instant> = discovery.next_due().filter(|_| compiler.is_some());
            let sinks_due: Option<Instant> = compiler.as_ref().map(sink_due);
            let request: Option<LocationRuntimeRequest> = tokio::select! {
                request = requests.recv() => match request {
                    Some(request) => Some(request),
                    None => break,
                },
                () = sleep_until(due.into_iter().chain(sinks_due).min()) => None,
            };
            let Some(request) = request else {
                compiler = report_compiler_sinks(compiler.take(), (options, controls.1)).await?;
                if due.is_none_or(|due| due > Instant::now()) {
                    continue;
                }
                compiler = check_discovered(compiler.take(), &mut discovery, (controls, &requests))
                    .await?;
                if requests.is_closed() {
                    break;
                }
                continue;
            };
            let carried_on;
            (compiler, carried_on) = match request {
                LocationRuntimeRequest::Publish(request) => {
                    let before: Vec<PathStamp> =
                        std::mem::replace(&mut sources, request.python_sources.clone());
                    publish(
                        (options, script),
                        compiler.take(),
                        (request, &before),
                        (&mut discovery, controls),
                    )
                    .await?
                }
                LocationRuntimeRequest::Plan(request) => {
                    plan(
                        (options, script),
                        (compiler.take(), &sources),
                        (request, &requests),
                    )
                    .await?
                }
            };
            if !carried_on {
                break;
            }
        }
        Ok(())
    }
    .await;
    stop_location_runtime(compiler).await?;
    result
}

/// Publish one generation; false when its requester stopped waiting, which only shutdown does.
async fn publish(
    (options, script): (&LocationServe, &Path),
    compiler: Option<LocationCompiler>,
    (mut request, before): (LocationCompileRequest, &[PathStamp]),
    (discovery, (republish, (bearer, session_id))): (&mut LocationDiscovery, DiscoveryControls<'_>),
) -> Result<(Option<LocationCompiler>, bool), ControlError> {
    let compiler: Option<LocationCompiler> =
        restarted_for_changes(options, compiler, &request.python_sources).await?;
    let publication = discovery.publish_request(
        request.generation,
        (before, &request.python_sources),
        republish.borrow().rediscovers,
    );
    let mut active = match compiler {
        Some(active) => active,
        None => open_location_runtime(options, script, request.python_sources.clone())?,
    };
    let session = (bearer, session_id);
    let generation: i64 = request.generation;
    let (publishing, mut sending) = mpsc::unbounded_channel();
    let result = {
        let exchange = exchange_reply::<LocationLoad>(
            &mut active,
            &publication,
            (
                "publication record",
                Some((PUBLISH_PROGRESS_KEY, &publishing)),
            ),
        );
        tokio::pin!(exchange);
        loop {
            tokio::select! {
                _ = request.reply.closed() => break None,
                result = &mut exchange => break Some(result),
                Some(_) = sending.recv() => {
                    let health = LocationHealth::Publishing { generation };
                    report_location_health(options, bearer, session_id, health).await;
                }
            }
        }
    };
    let Some(result) = result else {
        return Ok((Some(active), false));
    };
    if let Ok(load) = &result {
        discovered(options, session, (request.generation, load, &*discovery)).await;
        discovery.published(load, Instant::now());
    }
    let failed = result.is_err();
    let _ = request
        .reply
        .send(result.map_err(|error| error.to_string()));
    if failed {
        stop_location_runtime(Some(active)).await?;
        return Ok((None, true));
    }
    Ok((Some(active), true))
}

/// Plan one preview; an ended lease lets it finish so the held project survives, and only shutdown stops it. A group plan is one call, so an ended lease waits for all its remaining members, which usually costs less than compiling the project again.
async fn plan(
    (options, script): (&LocationServe, &Path),
    (compiler, sources): (Option<LocationCompiler>, &[PathStamp]),
    (mut request, requests): (LocationPlanRequest, &mpsc::Receiver<LocationRuntimeRequest>),
) -> Result<(Option<LocationCompiler>, bool), ControlError> {
    let compiler: Option<LocationCompiler> =
        restarted_for_changes(options, compiler, sources).await?;
    let mut active = match compiler {
        Some(active) => active,
        None => open_location_runtime(options, script, sources.to_vec())?,
    };
    let result = {
        let exchange = exchange_reply::<serde_json::Value>(
            &mut active,
            &request.request,
            ("plan", Some((PLAN_PROGRESS_KEY, &request.progress))),
        );
        tokio::pin!(exchange);
        tokio::select! {
            () = request.reply.closed() => {
                if requests.is_closed() {
                    None
                } else {
                    Some((&mut exchange).await)
                }
            },
            result = &mut exchange => Some(result),
        }
    };
    let Some(result) = result else {
        return Ok((Some(active), false));
    };
    let failed = result.is_err();
    let _ = request
        .reply
        .send(result.map_err(|error| error.to_string()));
    if failed {
        stop_location_runtime(Some(active)).await?;
        return Ok((None, true));
    }
    Ok((Some(active), true))
}
