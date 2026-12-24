//! A SQLBuild target's node list is its current snapshot's catalog, each node's state comes from its builds, attempts, checks and freshness, and the changed build is shown beside them.

use std::sync::Arc;

use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::node_states::models::TargetView;
use dagnet_server::node_states::types::{CheckHost, NodeStateHost, TargetRead};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::{ControlStore, ControlTransaction};
use uuid::Uuid;

use crate::node_states::_helpers::reads::read_target;
use crate::node_states::models::{NodeState, NodeStatesExtra};
use crate::runs::models::SqlRunHost;
use crate::snapshots::models::SnapshotNode;
use crate::warehouse_history::main::checks::check_results::check_results;
use crate::warehouse_history::main::checks::read_latest_checks::read_latest_checks;
use crate::warehouse_history::main::checks::read_person_check_evidence::read_person_check_evidence;
use crate::warehouse_history::main::runs::read_person_run_check_evidence::read_person_run_check_evidence;
use crate::warehouse_history::models::{CheckEvidence, CheckResult};
use crate::warehouse_metadata::models::CatalogNodeRecord;

impl NodeStateHost for SqlRunHost {
    type Record = CatalogNodeRecord;
    type State = NodeState;
    type Extra = NodeStatesExtra;
    /// The definition fields the states derive from, by node key.
    type Inputs = Vec<(String, SnapshotNode)>;
    async fn read_target(
        store: &ControlStore,
        scope: (Uuid, &str),
        previous: Option<Arc<TargetView<Self>>>,
    ) -> Result<TargetRead<Self>, ControlError> {
        read_target(store, scope, previous).await
    }
}

/// A check's results are its audit results; reading the rows one kept needs view.evidence and is audited.
impl CheckHost for SqlRunHost {
    type CheckResult = CheckResult;
    type Evidence = CheckEvidence;
    async fn latest_checks(
        transaction: ControlTransaction,
        scope: (Uuid, &str),
    ) -> Result<(ControlTransaction, Vec<CheckResult>), ControlError> {
        read_latest_checks(transaction, scope).await
    }
    async fn check_history(
        transaction: ControlTransaction,
        check: (Uuid, &str, &str),
        limit: u32,
    ) -> Result<(ControlTransaction, Vec<CheckResult>), ControlError> {
        let (transaction, rows) = check_results(transaction, check, limit).await?;
        let results: Vec<CheckResult> = rows
            .into_iter()
            .map(|row| CheckResult::new(row.event_id, row.record, row.ignored))
            .collect();
        Ok((transaction, results))
    }
    async fn check_evidence(
        store: &ControlStore,
        credentials: (&AuditContext, Uuid),
        check: (Uuid, &str, &str),
        event_id: Uuid,
    ) -> Result<Option<CheckEvidence>, ControlError> {
        read_person_check_evidence(store, credentials, check, event_id).await
    }
    async fn run_check_evidence(
        store: &ControlStore,
        credentials: (&AuditContext, Uuid),
        result: ((Uuid, &str, Uuid), &str),
        default_role: DefaultRole,
    ) -> Result<Option<CheckEvidence>, ControlError> {
        read_person_run_check_evidence(store, credentials, result, default_role).await
    }
}
