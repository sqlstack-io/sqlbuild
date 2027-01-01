//! Bind the host's container identity, job resources and invocation to the launcher.
use crate::workers::_helpers::invocation::{
    arguments, checkout_environment, environment, excluded,
};
use crate::workers::constants::{CLAIM_LABEL, DOCKER_IDENTITY};
use dagnet_server::runs::models::RunKind;
use dagnet_server::sandbox_workers::models::{
    DockerRunProcess, DockerSandboxWorker, LaunchFailure, SandboxWorker,
};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::declarations::main::jobs::job_resources::job_resources;
use sqlbuild_orchestration::runs::models::RunClaim;
pub(super) fn prepare(
    location: &DockerSandboxWorker,
    claim: &RunClaim,
) -> Result<DockerRunProcess, ControlError> {
    let (prefix, _) = DOCKER_IDENTITY;
    DockerRunProcess::prepare(
        location,
        format!(
            "{prefix}-{}-{}",
            claim.request.location_id, claim.request.run_id
        ),
        (CLAIM_LABEL, claim.claim_id),
        claim.request.image_id.as_deref(),
    )
    .map(|process| process.with_run_labels(claim.request.location_id, claim.request.run_id))
}
pub(super) async fn launch(
    child: &DockerRunProcess,
    (store, location): (&ControlStore, &DockerSandboxWorker),
    (claim, bearer): (&RunClaim, &str),
    control_variable: &str,
) -> Result<(), LaunchFailure> {
    let resources = match (&claim.request.kind, &claim.request.job_key) {
        (RunKind::Job, Some(job_key)) => job_resources(store, (claim.request.snapshot_id, job_key))
            .await
            .map_err(LaunchFailure::Failed)?,
        _ => None,
    };
    let checkout = checkout_environment(store, claim)
        .await
        .map_err(LaunchFailure::Failed)?;
    child
        .launch(
            location,
            arguments(&SandboxWorker::Docker(location).scope(), claim),
            (
                environment(claim, bearer).into_iter().chain(checkout),
                |name: &str| excluded(name, control_variable),
            ),
            resources.unwrap_or_default(),
        )
        .await
}
