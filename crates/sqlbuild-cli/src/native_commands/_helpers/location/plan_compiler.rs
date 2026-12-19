//! A runtime that plans: the compiler task's warm one, or a plan slot's own.

use std::path::Path;
use std::sync::Arc;

use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_orchestration::platform::constants::PLAN_PROGRESS_KEY;
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::sync::{mpsc, watch};

use crate::native_commands::_helpers::location::compiler_restart::restarted_for_changes;
use crate::native_commands::_helpers::location::execution::{
    exchange_reply, open_location_runtime, python_sources, stop_location_runtime,
};
use crate::native_commands::models::{
    LocationCompiler, LocationPlanRequest, LocationRuntimeRequest, LocationServe, PlanSlotInputs,
};

/// Plan in a plan slot's own runtime, from the Python sources of the inputs slots plan against; it ends once its slot stops asking.
pub(crate) async fn run_plan_compiler(
    (options, script): (&LocationServe, &Path),
    (mut requests, inputs): (
        mpsc::Receiver<LocationRuntimeRequest>,
        watch::Receiver<Option<Arc<PlanSlotInputs>>>,
    ),
) -> Result<(), ControlError> {
    let mut compiler: Option<LocationCompiler> = None;
    let result = async {
        while let Some(request) = requests.recv().await {
            let LocationRuntimeRequest::Plan(request) = request else {
                continue;
            };
            let sources: Vec<PathStamp> = inputs
                .borrow()
                .as_deref()
                .map(|inputs| python_sources(&inputs.observed))
                .unwrap_or_default();
            let carried_on;
            (compiler, carried_on) = plan_in_runtime(
                (options, script),
                (compiler.take(), &sources),
                (request, &requests),
            )
            .await?;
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

/// Plan one preview; an ended lease lets it finish so the held project survives, and only shutdown stops it. A group plan is one call, so an ended lease waits for all its remaining members, which usually costs less than compiling the project again.
pub(crate) async fn plan_in_runtime(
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
