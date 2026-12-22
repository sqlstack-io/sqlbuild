//! Direct database ownership authorizes bootstrap, not an untrusted HTTP request or supplied role.
use crate::native_commands::_helpers::admin::actions::{check_request, job_request, perform};

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

use crate::native_commands::_helpers::admin::store::open_admin_store;
use crate::native_commands::types::AdminDone;
use dagnet_commands::admin::main::control_admin::control_admin;
use dagnet_commands::admin::models::ControlAdmin;
use dagnet_commands::argv::models::Namespace;
use sqlbuild_orchestration::platform::models::LocationWorkRequest;
use sqlbuild_orchestration::runs::models::JobRunRequest;

pub(crate) async fn run_admin(namespace: &Namespace) -> Result<AdminDone, ControlError> {
    let action: ControlAdmin<JobRunRequest, LocationWorkRequest> =
        control_admin(namespace, job_request, check_request)?;
    let store: ControlStore = open_admin_store(namespace).await?;
    dagnet_commands::admin::main::run_admin::run_admin::<
        sqlbuild_orchestration::authorization::models::Action,
        _,
        _,
        _,
    >(
        &store,
        sqlbuild_orchestration::authorization::constants::SERVICE_KEY_PREFIX,
        action,
        perform,
    )
    .await
}
