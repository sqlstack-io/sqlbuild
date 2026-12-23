//! A person sees a group run's root failures with view on every current node, as its member nodes; an unknown run is refused alike.

use uuid::Uuid;

use crate::run_core::group_outcomes::models::JobGroupRootFailure;
use crate::run_core::runs::_helpers::groups::root_failures::root_failures;
use crate::runs::_helpers::lifecycle::person_run_read::person_run_read;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

/// `None` when the run is not in this location and target; empty for a run with no failed member. Authorization runs first either way.
pub async fn list_person_root_failures(
    store: &ControlStore,
    person: (&AuditContext, Uuid),
    run: (Uuid, &str, Uuid),
    default_role: DefaultRole,
) -> Result<Option<Vec<JobGroupRootFailure>>, ControlError> {
    person_run_read(
        store,
        (person, run),
        default_role,
        root_failures::<crate::runs::models::SqlRunHost>,
    )
    .await
}
