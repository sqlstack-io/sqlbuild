//! Both launchers hand off the same scoped invocation and exclude privileged credentials.

use crate::launcher::constants::WORKER_CHECKOUT;
use crate::native_commands::constants::DEFAULT_CONTROL_DATABASE_VARIABLE;
use dagnet_commands::server_config::constants::CONTROL_URL_FILE_SUFFIX;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_core::process_environment::constants::INVOCATION_CONTEXT_ENV;
use sqlbuild_core::process_environment::constants::RUN_TOKEN_VARIABLE;
use sqlbuild_orchestration::platform::constants::PLATFORM_WEBHOOK_VARIABLE;
use sqlbuild_orchestration::runs::models::RunClaim;
use sqlbuild_orchestration::webhooks::constants::SECURITY_AUDIT_WEBHOOK_VARIABLE;
use sqlbuild_recall::records::constants::SQLBUILD_INTEGRATION_NAME;

use dagnet_server::sandbox_workers::models::SandboxWorkerScope;

pub(in crate::workers) fn arguments(
    scope: &SandboxWorkerScope<'_>,
    claim: &RunClaim,
) -> Vec<String> {
    [
        "location".into(),
        "execute".into(),
        "--server".into(),
        scope.server_url.to_owned(),
        "--location-id".into(),
        scope.location_id.to_string(),
        "--target".into(),
        scope.target.to_owned(),
        "--run-id".into(),
        claim.request.run_id.to_string(),
        "--claim-id".into(),
        claim.claim_id.to_string(),
        "--project-dir".into(),
    ]
    .into()
}

pub(in crate::workers) fn excluded(name: &str, control_variable: &str) -> bool {
    let control =
        |name: &str| name == control_variable || name == DEFAULT_CONTROL_DATABASE_VARIABLE;
    control(name)
        || name
            .strip_suffix(CONTROL_URL_FILE_SUFFIX)
            .is_some_and(control)
        || name == PLATFORM_WEBHOOK_VARIABLE
        || name == SECURITY_AUDIT_WEBHOOK_VARIABLE
        || matches!(
            name,
            "SQLBUILD_CONTROL_DATABASE_URL" | "SQLBUILD_LOCATION_TOKEN" | "SQLBUILD_RUN_TOKEN"
        )
        || name == INVOCATION_CONTEXT_ENV
        || name == WORKER_CHECKOUT
}

pub(super) async fn checkout_environment(
    store: &ControlStore,
    claim: &RunClaim,
) -> Result<Option<(&'static str, String)>, ControlError> {
    let request = &claim.request;
    let source = dagnet_store::snapshots::main::default_source::default_source(
        store,
        (request.location_id, &request.target, request.snapshot_id),
    )
    .await?;
    let Some(source) = source else {
        return Ok(None);
    };
    let checkout = sqlbuild_orchestration::platform::models::Checkout {
        snapshot_id: request.snapshot_id,
        source,
    };
    let payload = serde_json::to_string(&checkout)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok(Some((WORKER_CHECKOUT, payload)))
}

pub(in crate::workers) fn environment(
    claim: &RunClaim,
    bearer: &str,
) -> [(&'static str, String); 2] {
    let mut integration = serde_json::json!({
        "name": SQLBUILD_INTEGRATION_NAME,
        "run_id": claim.request.run_id,
        "job_name": claim.request.job_key,
    });
    if let Some(group) = &claim.job_group_key {
        integration["group_name"] = group.as_str().into();
    }
    if let Some(group_run_id) = claim.request.parent_run_id {
        integration["group_run_id"] = group_run_id.to_string().into();
    }
    if let Some(retry) = claim.request.retry {
        integration["retry_number"] = retry.attempt.into();
    }
    [
        (RUN_TOKEN_VARIABLE, bearer.into()),
        (
            INVOCATION_CONTEXT_ENV,
            serde_json::json!({"run_id": claim.request.run_id, "integration": integration})
                .to_string(),
        ),
    ]
}
