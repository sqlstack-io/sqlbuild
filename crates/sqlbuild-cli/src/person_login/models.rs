use serde::Deserialize;
/// The parts of `GET /api/control/bootstrap` that name the location targets a person can view.
#[derive(Debug, Deserialize)]
pub(super) struct Bootstrap {
    pub(super) access: BootstrapAccess,
}

#[derive(Debug, Deserialize)]
pub(super) struct BootstrapAccess {
    pub(super) locations: Vec<LocationTarget>,
}

#[derive(Debug, Deserialize)]
pub(super) struct LocationTarget {
    pub(super) location_id: uuid::Uuid,
    pub(super) name: String,
    pub(super) target: String,
}

use sqlbuild_orchestration::run_core::group_outcomes::models::JobGroupRootFailure;
use sqlbuild_orchestration::runs::models::{RunNodeFailure, RunNodeRecord, RunRecord};
#[derive(Debug)]
pub(crate) struct RunViews;
impl dagnet_commands::person_login::types::RunViews for RunViews {
    fn started_at(run: &Self::Run) -> Option<chrono::DateTime<chrono::Utc>> {
        run.started_at
    }
    fn ended_at(run: &Self::Run) -> Option<chrono::DateTime<chrono::Utc>> {
        run.ended_at
    }
    fn status_reason(run: &Self::Run) -> Option<&str> {
        run.status_reason.as_deref()
    }
    fn is_adhoc(run: &Self::Run) -> bool {
        run.kind == sqlbuild_orchestration::run_core::runs::models::RunKind::Adhoc
    }
    fn root(failure: &Self::Root) -> (&str, Option<&str>, i64) {
        (
            &failure.job_key,
            failure.node_key.as_deref(),
            failure.blocked_node_count,
        )
    }
    fn error(failure: &Self::Failure) -> (&str, Option<&str>) {
        (&failure.node_key, failure.message.as_deref())
    }
    type Run = RunRecord;
    type Node = RunNodeRecord;
    type Failure = RunNodeFailure;
    type Root = JobGroupRootFailure;
    fn queued_at(run: &Self::Run) -> chrono::DateTime<chrono::Utc> {
        run.queued_at
    }
    fn job(run: &Self::Run) -> Option<&str> {
        run.job_key.as_deref()
    }
    fn failed_key(node: &Self::Node) -> Option<&str> {
        (node.status == crate::person_login::constants::FAILED_NODE).then_some(&node.node_key)
    }
}
