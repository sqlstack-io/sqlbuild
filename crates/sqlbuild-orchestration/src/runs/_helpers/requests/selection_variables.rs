//! The Plan page's variables, built from a publication's variables document and its jobs' settings.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::declarations::constants::WITHHELD_SETTING;
use crate::declarations::models::Definitions;
use crate::runs::main::listings::shown_variables::shown_variables;
use crate::snapshots::constants::VARIABLES_DOCUMENT;
use crate::snapshots::models::PublishedVariables;
use dagnet_server::runs::models::{JobVariableValue, SelectionVariable, SelectionVariables};
use dagnet_store::store::errors::ControlError;

/// Each variable in `documents` or set by a job in `definitions`, with values only when `values`.
pub(in crate::runs) fn selection_variables(
    snapshot_id: Uuid,
    documents: &BTreeMap<String, Value>,
    definitions: Definitions,
    values: bool,
) -> Result<SelectionVariables, ControlError> {
    let published = published_variables(documents)?;
    let jobs = job_values(definitions);
    let names: BTreeSet<&String> = published
        .values
        .keys()
        .chain(published.declarations.keys())
        .chain(published.target_values.keys())
        .chain(published.readers.keys())
        .chain(jobs.keys())
        .collect();
    Ok(SelectionVariables {
        snapshot_id: Some(snapshot_id),
        any_readers: published.python_readers.len(),
        variables: names
            .into_iter()
            .map(|name| variable(name, (&published, &jobs), values))
            .collect(),
    })
}

/// The publication's variables document, or an empty one when it has none.
fn published_variables(
    documents: &BTreeMap<String, Value>,
) -> Result<PublishedVariables, ControlError> {
    let Some(document) = documents.get(VARIABLES_DOCUMENT) else {
        return Ok(PublishedVariables::default());
    };
    PublishedVariables::deserialize(document)
        .map_err(|error| ControlError::Invalid(format!("variables document: {error}")))
}

/// Each job's own value for each variable its settings set, by variable name.
fn job_values(definitions: Definitions) -> BTreeMap<String, Vec<JobVariableValue>> {
    let mut jobs: BTreeMap<String, Vec<JobVariableValue>> = BTreeMap::new();
    for (job, definition) in definitions.jobs {
        for set in shown_variables(definition.work.run_settings(&definition.settings), true).1 {
            jobs.entry(set.name).or_default().push(JobVariableValue {
                job: job.clone(),
                value: set.value.unwrap_or(Value::Null),
            });
        }
    }
    jobs
}

/// `value`, or the withheld marker for a reader who may not see values.
fn shown(value: Value, values: bool) -> Value {
    if values {
        value
    } else {
        Value::String(WITHHELD_SETTING.into())
    }
}

/// The values the jobs set for `name`, each shown or withheld.
fn shown_jobs(set: &[JobVariableValue], values: bool) -> Vec<JobVariableValue> {
    set.iter()
        .map(|job| JobVariableValue {
            job: job.job.clone(),
            value: shown(job.value.clone(), values),
        })
        .collect()
}

/// One variable as the reader may see it; an allowed list is withheld with the values it would give away.
fn variable(
    name: &String,
    (published, jobs): (
        &PublishedVariables,
        &BTreeMap<String, Vec<JobVariableValue>>,
    ),
    values: bool,
) -> SelectionVariable {
    let declaration = published.declarations.get(name);
    SelectionVariable {
        name: name.clone(),
        declared: declaration.is_some() || published.values.contains_key(name),
        description: declaration.and_then(|declared| declared.description.clone()),
        allowed: declaration
            .and_then(|declared| declared.allowed.clone())
            .filter(|_| values),
        project_default: published
            .values
            .get(name)
            .cloned()
            .map(|value| shown(value, values)),
        target_value: published
            .target_values
            .get(name)
            .cloned()
            .map(|value| shown(value, values)),
        jobs: shown_jobs(jobs.get(name).map_or(&[], Vec::as_slice), values),
        read_by: published.readers.get(name).map_or(0, BTreeSet::len),
    }
}
