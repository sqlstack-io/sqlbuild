//! One read-only transaction reads the current snapshot's catalog, unless it is already held, and every node's state.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::node_states::_helpers::freshness::{newest_observations, node_freshness};
use crate::node_states::_helpers::status::{StatusNode, apply_statuses};
use crate::node_states::models::{ChangedBuild, ChangedBuildNodes, NodeState, NodeStatesExtra};
use crate::runs::models::SqlRunHost;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use crate::snapshots::models::SnapshotNode;
use crate::warehouse_history::main::checks::read_node_check_counts::read_node_check_counts;
use crate::warehouse_metadata::main::node_reads::{
    catalog_node::catalog_node, definition_evidences::definition_evidences,
    destination::destination, last_outcome::last_outcome, latest_attempts::latest_attempts,
    latest_fingerprints::latest_fingerprints,
};
use crate::warehouse_metadata::models::{
    CatalogNodeBuild, CatalogNodeOutcome, DefinitionEvidence, FingerprintQuery,
};
use dagnet_server::node_states::models::{SnapshotCatalog, TargetView};
use dagnet_server::node_states::types::TargetRead;
use dagnet_server::snapshots::main::read_current_record::read_current_record;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// The definition fields node states read: build name and destination, planner identity, a source's loader and freshness entry and its relation.
const STATE_FIELDS: [&str; 8] = [
    "name",
    "destination",
    "planner_identity",
    "entry",
    "namespace",
    "database",
    "schema",
    "table",
];
/// The snapshot node kinds of a Python loader, which runs under the key of each source it loads, and a source.
const LOADER_KIND: &str = "loader";
const SOURCE_KIND: &str = "source";
const VIEW_MATERIALIZATION: &str = "view";
const FAILED_OUTCOME: &str = "failed";

/// The current catalog, reusing `previous`'s while the snapshot is unchanged, its node states and changed build.
pub(crate) async fn read_target(
    store: &ControlStore,
    (location_id, target): (Uuid, &str),
    previous: Option<Arc<TargetView<SqlRunHost>>>,
) -> Result<TargetRead<SqlRunHost>, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let snapshot_id = snapshot.map(|snapshot| snapshot.snapshot_id);
    let held = previous.map(|view| view.catalog.clone());
    let (transaction, catalog) = match (held, snapshot_id) {
        (Some(held), _) if held.snapshot_id == snapshot_id => (transaction, held),
        (_, None) => (
            transaction,
            Arc::new(SnapshotCatalog::new(None, Vec::new(), Vec::new())),
        ),
        (_, Some(snapshot_id)) => {
            commit(transaction).await?;
            let catalog = shared_catalog(store, snapshot_id).await?;
            (begin(store, TransactionMode::Read).await?, catalog)
        }
    };
    let (transaction, states) = node_states(transaction, (location_id, target), &catalog).await?;
    let (transaction, changed_build) = changed_build(transaction, (location_id, target)).await?;
    commit(transaction).await?;
    Ok((catalog, states, NodeStatesExtra { changed_build }))
}

/// The location's newest changed build, only when it was planned for the current snapshot's generation.
async fn changed_build(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, Option<ChangedBuild>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT b.generation, b.reported_at, b.report_json FROM sqb_changed_builds b \
         JOIN sqb_current_snapshots c ON c.location_id=b.location_id AND c.target=b.target \
         JOIN sqb_snapshots s ON s.snapshot_id=c.snapshot_id \
         WHERE b.location_id=$1 AND b.target=$2 AND s.generation=b.generation",
        vec![Parameter::Id(location_id), Parameter::Text(target.into())],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok((transaction, None));
    };
    let invalid =
        |error: serde_json::Error| ControlError::Invalid(format!("stored changed build: {error}"));
    let report: ChangedBuildNodes =
        serde_json::from_value(row["report_json"].clone()).map_err(invalid)?;
    Ok((
        transaction,
        Some(ChangedBuild {
            generation: row["generation"].as_i64().unwrap_or_default(),
            reported_at: serde_json::from_value(row["reported_at"].clone()).map_err(invalid)?,
            never_built: report.never_built,
            loads: report.loads,
            python_assets: report.python_assets,
            changed: report.changed,
            downstream: report.downstream,
            failing: report.failing,
        }),
    ))
}

/// The snapshot's catalog, built off the async snapshot_files from the shared copy of its nodes; the caller holds no transaction meanwhile, since that read runs in its own short transactions and may wait for the memory budget.
async fn shared_catalog(
    store: &ControlStore,
    snapshot_id: Uuid,
) -> Result<Arc<SnapshotCatalog<SqlRunHost>>, ControlError> {
    let nodes = snapshot_nodes(store, snapshot_id).await?;
    Ok(Arc::new(
        tokio::task::spawn_blocking(move || snapshot_catalog(snapshot_id, &nodes)).await?,
    ))
}

fn snapshot_catalog(
    snapshot_id: Uuid,
    nodes: &BTreeMap<String, SnapshotNode>,
) -> SnapshotCatalog<SqlRunHost> {
    #[cfg(test)]
    crate::snapshots::_helpers::whole_snapshot::count_copy(
        crate::snapshots::_helpers::whole_snapshot::BUILT_CATALOG,
    );
    let mut records = Vec::with_capacity(nodes.len());
    let mut inputs = Vec::with_capacity(nodes.len());
    for (key, node) in nodes {
        records.push(catalog_node(
            (key, node),
            snapshot_id,
            (None, None, false),
            Default::default(),
        ));
        let definition: Map<String, Value> = STATE_FIELDS
            .iter()
            .filter_map(|field| Some(((*field).to_owned(), node.definition.get(field)?.clone())))
            .collect();
        inputs.push((
            key.clone(),
            SnapshotNode {
                kind: node.kind.clone(),
                definition: Value::Object(definition),
                raw_sql: None,
                compiled_sql: None,
                python_source: None,
            },
        ));
    }
    SnapshotCatalog::new(Some(snapshot_id), records, inputs)
}

/// Builds are batched indexed seeks; attempts and check results are one read each. Statuses are worked out last, over every node.
async fn node_states(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    catalog: &SnapshotCatalog<SqlRunHost>,
) -> Result<(ControlTransaction, BTreeMap<String, NodeState>), ControlError> {
    let nodes: &[(String, SnapshotNode)] = &catalog.inputs;
    let mut positions: Vec<usize> = Vec::new();
    let mut queries: Vec<FingerprintQuery> = Vec::new();
    for (position, (_, node)) in nodes.iter().enumerate() {
        if let Some(query) = destination(node) {
            positions.push(position);
            queries.push(query);
        }
    }
    let (transaction, found) =
        latest_fingerprints(transaction, (location_id, target, &queries)).await?;
    let (transaction, attempts) = latest_attempts(transaction, (location_id, target)).await?;
    let loaded: HashMap<&str, Vec<&str>> = loaded_sources(nodes);
    let (transaction, mut checks) =
        read_node_check_counts(transaction, (location_id, target)).await?;
    let (transaction, observations) =
        newest_observations(transaction, (location_id, target)).await?;
    let (transaction, evidences) = definition_evidences(
        transaction,
        &positions
            .iter()
            .zip(&found)
            .map(|(position, build)| (&nodes[*position].1, build.as_ref()))
            .collect::<Vec<_>>(),
    )
    .await?;
    let mut builds: Vec<Option<CatalogNodeBuild>> = vec![None; nodes.len()];
    let mut changed: Vec<bool> = vec![false; nodes.len()];
    for ((position, build), evidence) in positions.iter().zip(found).zip(evidences) {
        changed[*position] = matches!(evidence, DefinitionEvidence::Changed { .. });
        builds[*position] = build.map(|(record, _, _)| CatalogNodeBuild {
            observed_at: record.observed_at,
            run_id: record.run_id,
            version_hash: record.version_hash,
        });
    }
    let tables: Vec<bool> = {
        let mut tables = vec![false; nodes.len()];
        positions
            .iter()
            .for_each(|position| tables[*position] = true);
        tables
    };
    let states: BTreeMap<String, NodeState> = nodes
        .iter()
        .zip(builds.into_iter().zip(changed))
        .map(|((key, node), (last_build, definition_changed))| {
            let attempt = newest_attempt(&attempts, key, node, &loaded);
            let last_outcome = last_outcome(attempt, last_build.as_ref());
            let checks = checks
                .remove(key.as_str())
                .or_else(|| checks.remove(&format!("{}:{key}", node.kind)))
                .unwrap_or_default();
            let source_freshness = if node.kind == SOURCE_KIND {
                node_freshness(&node.definition, &observations)
            } else {
                None
            };
            (
                key.clone(),
                NodeState {
                    last_build,
                    last_outcome,
                    definition_changed,
                    checks,
                    source_freshness,
                    ..NodeState::default()
                },
            )
        })
        .collect();
    let listed: HashSet<&str> = nodes.iter().map(|(key, _)| key.as_str()).collect();
    let status_nodes: Vec<StatusNode<'_>> = nodes
        .iter()
        .zip(&catalog.records)
        .zip(tables)
        .map(|(((key, node), record), has_table)| StatusNode {
            key,
            kind: &node.kind,
            has_table,
            view: record.materialization.as_deref() == Some(VIEW_MATERIALIZATION),
            upstream: listed_upstream(&record.dependencies, &listed),
        })
        .collect();
    let states = apply_statuses(&status_nodes, states);
    Ok((transaction, states))
}

/// The dependencies that are themselves listed, as the catalog draws them.
fn listed_upstream<'a>(dependencies: &'a [String], listed: &HashSet<&str>) -> Vec<&'a str> {
    dependencies
        .iter()
        .map(String::as_str)
        .filter(|upstream| listed.contains(upstream))
        .collect()
}

/// Each loader's name and the keys of the sources it loads, whose runs record its work.
pub(crate) fn loaded_sources(nodes: &[(String, SnapshotNode)]) -> HashMap<&str, Vec<&str>> {
    let mut loaded: HashMap<&str, Vec<&str>> = HashMap::new();
    for (key, node) in nodes.iter().filter(|(_, node)| node.kind == SOURCE_KIND) {
        if let Some(loader) = node.definition["entry"]["loader"].as_str() {
            loaded.entry(loader).or_default().push(key);
        }
    }
    loaded
}

/// A node's newest attempt; a loader's is the newest of the sources it loads, a failure first on a tie.
pub(crate) fn newest_attempt(
    attempts: &HashMap<String, CatalogNodeOutcome>,
    key: &str,
    node: &SnapshotNode,
    loaded: &HashMap<&str, Vec<&str>>,
) -> Option<CatalogNodeOutcome> {
    let own = attempts.get(key);
    let sources = (node.kind == LOADER_KIND)
        .then(|| node.definition["name"].as_str())
        .flatten()
        .and_then(|name| loaded.get(name))
        .into_iter()
        .flatten()
        .filter_map(|source| attempts.get(*source));
    own.into_iter()
        .chain(sources)
        .max_by_key(|attempt| (attempt.at, attempt.status == FAILED_OUTCOME))
        .cloned()
}
