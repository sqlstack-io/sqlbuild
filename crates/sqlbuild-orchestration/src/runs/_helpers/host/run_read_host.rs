//! What SQLBuild adds to the run core's person reads: withheld variable values, Recall events and output, project paths and lineage edges.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::runs::_helpers::host::launched_run_words::launched_run_words;
use crate::runs::_helpers::lifecycle::reads::run_edges_in;
use crate::runs::_helpers::lifecycle::withheld_vars::shown_runs;
use crate::runs::constants::RUN_LAUNCHED_EVENT;
use crate::runs::models::{RunEventRecord, RunRecord, SqlRunHost};
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::warehouse_history::main::runs::run_events_in::run_events_in;
use crate::warehouse_history::main::runs::run_output_in::run_output_in;
use crate::warehouse_history::models::RunOutput;
use dagnet_server::evidence::models::RunRecallScope;
use dagnet_server::runs::models::RunEdgeRecord;
use dagnet_server::runs::types::{NodePaths, RunEventPage, RunReadHost};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

impl RunReadHost for SqlRunHost {
    /// A page is shared until a change arrives; `shown_runs` withholds each reader's values on its own copy.
    fn copy_run_page(runs: &[RunRecord]) -> Option<Vec<RunRecord>> {
        Some(runs.to_vec())
    }

    async fn shown_runs(
        transaction: ControlTransaction,
        principal_id: Uuid,
        target: (Uuid, &str, BTreeSet<String>),
        runs: Vec<RunRecord>,
    ) -> Result<(ControlTransaction, Vec<RunRecord>), ControlError> {
        shown_runs(transaction, principal_id, target, runs).await
    }

    type Event = RunEventRecord;

    /// A launch event names the warehouses the run was launched on.
    async fn run_events(
        transaction: ControlTransaction,
        scope: &RunRecallScope,
        page: RunEventPage<'_>,
    ) -> Result<(ControlTransaction, Vec<RunEventRecord>), ControlError> {
        let (transaction, mut events) = run_events_in(transaction, scope, page).await?;
        let launched = events
            .iter()
            .any(|event| event.event_type == RUN_LAUNCHED_EVENT);
        let Some(run_id) = scope.run_id().filter(|_| launched) else {
            return Ok((transaction, events));
        };
        let (transaction, words) = launched_run_words(transaction, run_id).await?;
        for event in &mut events {
            if event.event_type == RUN_LAUNCHED_EVENT
                && let Some(message) = &mut event.message
            {
                message.push_str(&words);
            }
        }
        Ok((transaction, events))
    }

    type Output = RunOutput;

    async fn run_output(
        transaction: ControlTransaction,
        scope: &RunRecallScope,
    ) -> Result<(ControlTransaction, RunOutput), ControlError> {
        run_output_in(transaction, scope).await
    }

    fn output_summary(output: &RunOutput) -> Value {
        json!({"lines": output.lines.len(), "errors": output.errors.len()})
    }

    /// Read once per snapshot.
    async fn node_paths(
        mut transaction: ControlTransaction,
        nodes: BTreeMap<Uuid, BTreeSet<String>>,
    ) -> Result<(ControlTransaction, NodePaths), ControlError> {
        let mut paths: NodePaths = NodePaths::new();
        for (snapshot_id, selection) in nodes {
            let found;
            (transaction, found) =
                read_snapshot_nodes(transaction, snapshot_id, &selection).await?;
            for (node_key, node) in found {
                if let Some(path) = node.definition.get("path").and_then(Value::as_str) {
                    paths.insert((snapshot_id, node_key), path.replace('\\', "/"));
                }
            }
        }
        Ok((transaction, paths))
    }

    async fn run_edges(
        transaction: ControlTransaction,
        run_id: Uuid,
    ) -> Result<(ControlTransaction, Vec<RunEdgeRecord>), ControlError> {
        run_edges_in(transaction, run_id).await
    }
}

impl dagnet_server::api::types::PersonApiHost for SqlRunHost {
    const TARGET_DOCUMENTS: &'static [&'static str] =
        &[crate::snapshots::constants::SEMANTIC_DOCUMENT];
}

impl dagnet_server::api::types::ProjectReadHost for SqlRunHost {
    type Snapshot = crate::snapshots::models::PublishedSnapshot;
    const INVALID_TRIAL_IS_CONFLICT: bool = false;
}
