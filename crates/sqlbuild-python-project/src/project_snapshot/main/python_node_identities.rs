//! Python node identities in the snapshot, so a deploy that only changes code a node imports changes that node.

use std::collections::BTreeMap;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlbuild_orchestration::snapshots::models::SnapshotNode;
use sqlbuild_python_base::records::main::fields::field::field;

use crate::project_snapshot::constants::PYTHON_IDENTITY_NODES;

/// Each published asset, loader and check records its decorator hash and `planner_identity`: its version hash and each module's code hash by path.
pub fn python_node_identities(
    discovered_inputs: &Bound<'_, PyAny>,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    for (kind, collection) in PYTHON_IDENTITY_NODES {
        for item in field(discovered_inputs, collection)?.try_iter()? {
            let item = item?;
            let identity = field(&item, "identity")?;
            let name: String = field(&item, "name")?.extract()?;
            let Some(node) = nodes.get_mut(&format!("{kind}:{name}")) else {
                continue;
            };
            if identity.is_none() {
                continue;
            }
            let mut sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
            sources
                .entry(field(&identity, "source_path")?.extract()?)
                .or_default()
                .push(field(&identity, "source_hash")?.extract()?);
            for dependency in field(&identity, "dependencies")?.try_iter()? {
                let dependency = dependency?;
                sources
                    .entry(field(&dependency, "source_path")?.extract()?)
                    .or_default()
                    .push(field(&dependency, "source_hash")?.extract()?);
            }
            let modules: BTreeMap<String, String> = sources
                .into_iter()
                .map(|(path, mut hashes)| {
                    hashes.sort();
                    (path, format!("{:x}", Sha256::digest(hashes.join("\n"))))
                })
                .collect();
            let definition: Value =
                serde_json::from_str(&field(&identity, "definition_json")?.extract::<String>()?)
                    .map_err(|error| PyValueError::new_err(error.to_string()))?;
            let mut decorator = definition["decorator_config"].to_string();
            for setting in unrecorded_settings(kind) {
                decorator.push('\n');
                decorator.push_str(&field(&item, setting)?.repr()?.to_string());
            }
            node.definition["decorator_hash"] = json!(format!("{:x}", Sha256::digest(decorator)));
            node.definition["planner_identity"] = json!({
                "version_hash": field(&identity, "version_hash")?.extract::<String>()?,
                "modules": modules,
            });
        }
    }
    Ok(nodes)
}

/// Decorator settings that neither the snapshot definition nor `decorator_config` records, so a change to one is not read as a code change.
fn unrecorded_settings(kind: &str) -> &'static [&'static str] {
    match kind {
        "asset" => &["retry", "for_each", "targets"],
        "loader" => &["description", "targets"],
        _ => &["targets"],
    }
}
