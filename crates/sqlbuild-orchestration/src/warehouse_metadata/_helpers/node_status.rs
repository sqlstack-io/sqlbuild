//! Physical observations and planner-local definitions remain independent evidence dimensions.

use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use sqlbabel_fingerprint::{FingerprintDialect, FingerprintError};
use sqlbuild_core::fingerprint_identity::main::fingerprint_dialect::fingerprint_dialect;
use sqlbuild_core::fingerprint_identity::main::recorded_model_local_hash::recorded_model_local_hash;
use uuid::Uuid;

use crate::snapshots::constants::{COLUMNS_DOCUMENT, DESCRIPTIONS_KEY, MODEL_NODE_KIND};
use crate::snapshots::models::SnapshotNode;
use crate::warehouse_metadata::_helpers::fingerprint_reads::definition_texts;
use crate::warehouse_metadata::_helpers::ingestion::scoped_event_id;
use crate::warehouse_metadata::constants::CATALOG_EVENT_TABLE;
use crate::warehouse_metadata::models::{
    DeclaredColumn, DefinitionEvidence, FingerprintObservation, FingerprintQuery, PhysicalEvidence,
};
use dagnet_server::snapshots::main::read_snapshot_documents::read_snapshot_documents;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) fn destination(node: &SnapshotNode) -> Option<FingerprintQuery> {
    let destination = node.definition.get("destination")?;
    Some(FingerprintQuery {
        node_type: node.kind.clone(),
        node_name: node.definition["name"].as_str()?.into(),
        database: destination["database"].as_str().map(str::to_owned),
        schema: Some(destination["schema"].as_str()?.into()),
        name: Some(destination["name"].as_str()?.into()),
    })
}

/// A node's newest build: its record, recorded metadata JSON and recorded definition text hash.
pub(crate) type RecordedBuild = (FingerprintObservation, String, String);

/// Each node's definition evidence, reading the recorded texts its comparison re-fingerprints.
pub(crate) async fn definition_evidences(
    transaction: ControlTransaction,
    builds: &[(&SnapshotNode, Option<&RecordedBuild>)],
) -> Result<(ControlTransaction, Vec<DefinitionEvidence>), ControlError> {
    let hashes: BTreeSet<String> = builds
        .iter()
        .filter_map(|(node, build)| rehash_text(node, *build))
        .map(str::to_owned)
        .collect();
    let (transaction, texts): (ControlTransaction, HashMap<String, String>) =
        definition_texts(transaction, &hashes).await?;
    let evidences: Vec<DefinitionEvidence> = builds
        .iter()
        .map(|(node, build)| {
            let recorded_text: Option<&str> = rehash_text(node, *build)
                .and_then(|hash| texts.get(hash))
                .map(String::as_str);
            definition_evidence(node, *build, recorded_text)
        })
        .collect();
    Ok((transaction, evidences))
}

/// One node's definition evidence, reading the recorded text its comparison re-fingerprints.
pub(crate) async fn node_definition_evidence(
    transaction: ControlTransaction,
    node: &SnapshotNode,
    build: Option<&RecordedBuild>,
) -> Result<(ControlTransaction, DefinitionEvidence), ControlError> {
    let (transaction, evidences) = definition_evidences(transaction, &[(node, build)]).await?;
    let evidence: DefinitionEvidence =
        evidences
            .into_iter()
            .next()
            .unwrap_or(DefinitionEvidence::Unavailable {
                reason: "no definition evidence was read".into(),
                current_local_hash: None,
            });
    Ok((transaction, evidence))
}

/// The recorded text hash to re-fingerprint, for a model that differs and has a snapshot dialect.
fn rehash_text<'a>(node: &SnapshotNode, build: Option<&'a RecordedBuild>) -> Option<&'a str> {
    let (_, _, text_hash) = build?;
    (node.kind == MODEL_NODE_KIND
        && node.definition["planner_identity"].get("dialect").is_some()
        && matches!(
            definition_evidence(node, build, None),
            DefinitionEvidence::Changed { .. }
        ))
    .then_some(text_hash.as_str())
}

/// The planner's query fingerprint of `sql` under `dialect`, or `recorded` when it does not tokenize.
fn query_hash(sql: &str, dialect: Option<&str>, recorded: &str) -> String {
    let dialect = FingerprintDialect::from_name(fingerprint_dialect(dialect))
        .unwrap_or(FingerprintDialect::Generic);
    sqlbabel_fingerprint::query_fingerprint(sql, dialect)
        .unwrap_or_else(|_: FingerprintError| recorded.to_owned())
}

/// Compare planner-local identities, re-fingerprinting `recorded_text` under the snapshot's dialect.
pub(crate) fn definition_evidence(
    node: &SnapshotNode,
    build: Option<&RecordedBuild>,
    recorded_text: Option<&str>,
) -> DefinitionEvidence {
    let identity = &node.definition["planner_identity"];
    let current = identity["local_hash"].as_str();
    let recorded = build.and_then(|(record, metadata, _)| match node.kind.as_str() {
        "model" => {
            let definition_hash: String = recorded_text.zip(identity.get("dialect")).map_or_else(
                || record.definition_hash.clone(),
                |(text, dialect)| query_hash(text, dialect.as_str(), &record.definition_hash),
            );
            recorded_model_local_hash(&definition_hash, metadata)
        }
        _ => None,
    });
    match (current, recorded) {
        (Some(current), Some(recorded)) if current == recorded => DefinitionEvidence::Matched {
            local_hash: recorded,
        },
        (Some(current), Some(recorded)) => DefinitionEvidence::Changed {
            current_local_hash: current.into(),
            recorded_local_hash: recorded,
        },
        _ => DefinitionEvidence::Unavailable {
            reason: "comparable planner-local model identities are unavailable".into(),
            current_local_hash: current.map(str::to_owned),
        },
    }
}

pub(crate) async fn physical_evidence(
    transaction: ControlTransaction,
    (location_id, target, destination): (Uuid, &str, &FingerprintQuery),
) -> Result<(ControlTransaction, PhysicalEvidence), ControlError> {
    let relation_id = scoped_event_id(
        (location_id, target),
        (
            destination.database.as_deref(),
            destination.schema.as_deref().unwrap_or_default(),
            CATALOG_EVENT_TABLE,
        ),
        destination.name.as_deref().unwrap_or_default(),
    )?;
    let (transaction, rows) = query(transaction,
        "SELECT event_id,observed_at,record_json AS record FROM sqb_warehouse_catalog WHERE event_id=$1 AND location_id=$2 AND target=$3 LIMIT 1",
        vec![Parameter::Id(relation_id), Parameter::Id(location_id), Parameter::Text(target.into())]).await?;
    let evidence = match rows.into_iter().next() {
        Some(row) => PhysicalEvidence::Observed {
            observation: decode_row(row)?,
        },
        None => PhysicalEvidence::Unavailable {
            reason: "no retained physical catalog observation for the exact destination".into(),
        },
    };
    Ok((transaction, evidence))
}

/// The node's declared columns and its own description, as the snapshot's `columns` document keeps them.
pub(crate) async fn node_declared_columns(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (node_key, node): (&str, &SnapshotNode),
) -> Result<(ControlTransaction, Vec<DeclaredColumn>, Option<String>), ControlError> {
    let (transaction, documents) =
        read_snapshot_documents(transaction, snapshot_id, Some(&[COLUMNS_DOCUMENT])).await?;
    let document = documents.get(COLUMNS_DOCUMENT);
    let description =
        text(document.and_then(|columns| columns.get(DESCRIPTIONS_KEY)?.get(node_key)));
    let columns = declared_columns(node, document.and_then(|columns| columns.get(node_key)));
    Ok((transaction, columns, description))
}

/// A node's columns from its definition, each with the description its definition or its `columns` document entry declares; a described column the definition lacks follows them.
fn declared_columns(node: &SnapshotNode, document: Option<&Value>) -> Vec<DeclaredColumn> {
    let mut described: Vec<DeclaredColumn> = Vec::new();
    for (name, entry) in document.and_then(Value::as_object).into_iter().flatten() {
        if let Some(description) = text(entry.get("description")) {
            described.push(DeclaredColumn {
                name: name.clone(),
                data_type: None,
                description: Some(description),
            });
        }
    }
    let mut columns: Vec<DeclaredColumn> = Vec::new();
    for column in node.definition["columns"].as_array().into_iter().flatten() {
        let Some(name) = text(column.get("name")) else {
            continue;
        };
        columns.push(DeclaredColumn {
            data_type: text(column.get("type")),
            description: text(column.get("description")).or_else(|| documented(&described, &name)),
            name,
        });
    }
    for column in described {
        if !named(&columns, &column.name) {
            columns.push(column);
        }
    }
    columns
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

/// The description of the column named `name`, matched ignoring the case a warehouse may fold.
fn documented(columns: &[DeclaredColumn], name: &str) -> Option<String> {
    columns
        .iter()
        .find(|column| column.name.eq_ignore_ascii_case(name))?
        .description
        .clone()
}

/// Whether a column is named `name`, ignoring case.
fn named(columns: &[DeclaredColumn], name: &str) -> bool {
    columns
        .iter()
        .any(|column| column.name.eq_ignore_ascii_case(name))
}
