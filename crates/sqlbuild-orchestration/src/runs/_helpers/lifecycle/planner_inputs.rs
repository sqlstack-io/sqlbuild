//! The selector resources and jobs planning reads from a published snapshot's nodes and declarations.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::declarations::models::Definitions;
use crate::runs::models::{PlannerResource, PublishedJobs};
use crate::snapshots::constants::GRAPH_KINDS;
use crate::snapshots::models::SnapshotNode;

/// Python node kinds, in the order the CLI discovers them.
const PYTHON_NODE_KINDS: [&str; 3] = ["asset", "loader", "check"];
/// SQL unit tests, which `test:` selects; each lists the models it tests.
const SQL_TEST_KIND: &str = "sql_test";
/// Audits, which only `audit:` and the run selectors select, never a node's upstream or downstream.
const AUDIT_KIND: &str = "audit";
/// Where a SQL unit test's definition lists the models it tests.
const SQL_TEST_MODELS_POINTER: &str = "/test/payload/expected_model_names";
/// Marks the source node an intermediate loader writes, which the CLI's SQL graph does not list.
const INTERMEDIATE_LOADER_FIELD: &str = "intermediate_loader";

/// The jobs and groups `definitions` declare, with each job's written `select` and `exclude`, its file and its settings.
pub(crate) fn published_jobs(definitions: Definitions) -> PublishedJobs {
    let mut written: BTreeMap<String, (Vec<String>, Vec<String>)> = BTreeMap::new();
    for (name, job) in &definitions.jobs {
        if job.select.is_some() {
            let select: Vec<String> = written_tokens(job.select.as_deref());
            written.insert(
                name.clone(),
                (select, written_tokens(job.exclude.as_deref())),
            );
        }
    }
    PublishedJobs {
        selections: definitions
            .jobs
            .iter()
            .map(|(name, job)| (name.clone(), job.selection.clone()))
            .chain(
                definitions
                    .groups
                    .iter()
                    .map(|(name, group)| (name.clone(), group.job.selection.clone())),
            )
            .collect(),
        groups: definitions
            .groups
            .iter()
            .map(|(name, group)| (name.clone(), group.jobs.keys().cloned().collect()))
            .collect(),
        written,
        files: definitions
            .jobs
            .iter()
            .chain(
                definitions
                    .groups
                    .iter()
                    .map(|(name, group)| (name, &group.job)),
            )
            .filter_map(|(name, job)| Some((name.clone(), job.declared_at.as_ref()?.path.clone())))
            .collect(),
        settings: definitions
            .jobs
            .into_iter()
            .map(|(name, job)| (name, job.settings))
            .collect(),
    }
}


/// The selector graph rebuilt from published definitions, in the CLI's kind order, then audits and SQL unit tests; sources intermediate loaders write are selected through their loader.
pub(crate) fn planner_resources(nodes: &BTreeMap<String, SnapshotNode>) -> Vec<PlannerResource> {
    let mut resources: Vec<PlannerResource> = Vec::new();
    for kind in GRAPH_KINDS.iter().chain(&PYTHON_NODE_KINDS) {
        for (key, node) in nodes {
            let definition = &node.definition;
            if node.kind != *kind || definition.get(INTERMEDIATE_LOADER_FIELD).is_some() {
                continue;
            }
            let (tags, folder) = match *kind {
                "model" => (
                    definition.pointer("/config/tags"),
                    Some(model_folder(definition)),
                ),
                "seed" => (definition.pointer("/schema/tags"), None),
                _ if PYTHON_NODE_KINDS.contains(kind) => {
                    (definition.get("tags"), Some(model_folder(definition)))
                }
                _ => (definition.get("tags"), None),
            };
            resources.push(PlannerResource {
                key: key.clone(),
                deps: texts(definition.get("deps")),
                tags: texts(tags),
                folder,
                loader: definition
                    .pointer("/entry/loader")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            });
        }
    }
    resources.extend(
        nodes
            .iter()
            .filter(|(_, node)| node.kind == AUDIT_KIND)
            .map(|(key, _)| PlannerResource {
                key: key.clone(),
                deps: Vec::new(),
                tags: Vec::new(),
                folder: None,
                loader: None,
            }),
    );
    resources.extend(
        nodes
            .iter()
            .filter(|(_, node)| node.kind == SQL_TEST_KIND)
            .map(|(key, node)| PlannerResource {
                key: key.clone(),
                deps: tested_models(&node.definition),
                tags: Vec::new(),
                folder: None,
                loader: None,
            }),
    );
    resources
}

/// The model file's folder relative to the project, with `/` separators whichever platform published it.
fn model_folder(definition: &Value) -> String {
    let path = definition
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .replace('\\', "/");
    path.rsplit_once('/')
        .map_or_else(|| ".".to_owned(), |(folder, _)| folder.to_owned())
}

/// The model keys a SQL unit test tests.
fn tested_models(definition: &Value) -> Vec<String> {
    texts(definition.pointer(SQL_TEST_MODELS_POINTER))
        .into_iter()
        .map(|model| format!("model:{model}"))
        .collect()
}

fn texts(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// A job's `select` or `exclude` text as written, split into its tokens.
fn written_tokens(text: Option<&str>) -> Vec<String> {
    text.unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}
