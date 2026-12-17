//! The project's variables on a target's current publication: names for every reader, values for one with view.sql.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_listed_nodes::authorize_listed_nodes;
use crate::credentials::models::{AuditContext, DefaultRole};
use crate::declarations::constants::WITHHELD_SETTING;
use crate::declarations::main::frozen_definitions::frozen_definitions;
use crate::runs::main::listings::reads_variable_values::reads_variable_values;
use crate::runs::main::listings::shown_variables::shown_variables;
use crate::runs::models::{JobVariableValue, SelectionVariable, SelectionVariables};
use crate::snapshots::constants::VARIABLES_DOCUMENT;
use crate::snapshots::main::reads::read_current_record::read_current_record;
use crate::snapshots::main::reads::read_snapshot_documents::read_snapshot_documents;
use crate::snapshots::models::PublishedVariables;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

/// Every variable the project declares, the target or a job sets, or SQL reads, by name; empty before the first publication.
pub async fn read_selection_variables(
    store: &ControlStore,
    (context, principal): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    default_role: DefaultRole,
) -> Result<SelectionVariables, ControlError> {
    let (transaction, _, current) = authorize_listed_nodes(
        begin(store, TransactionMode::Read).await?,
        (context, principal),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, snapshot) = read_current_record(transaction, (location_id, target)).await?;
    let Some(snapshot) = snapshot else {
        commit(transaction).await?;
        return Ok(SelectionVariables::default());
    };
    let (transaction, documents) = read_snapshot_documents(
        transaction,
        snapshot.snapshot_id,
        Some(&[VARIABLES_DOCUMENT]),
    )
    .await?;
    let (transaction, mut frozen) = frozen_definitions(transaction, [snapshot.snapshot_id]).await?;
    let definitions = frozen.take(snapshot.snapshot_id)?;
    let (transaction, values) =
        reads_variable_values(transaction, principal, (location_id, target, current)).await?;
    commit(transaction).await?;
    let published: PublishedVariables = match documents.get(VARIABLES_DOCUMENT) {
        Some(document) => PublishedVariables::deserialize(document)
            .map_err(|error| ControlError::Invalid(format!("variables document: {error}")))?,
        None => PublishedVariables::default(),
    };
    let mut jobs: BTreeMap<String, Vec<JobVariableValue>> = BTreeMap::new();
    for (job, definition) in definitions.jobs {
        for variable in shown_variables(definition.run_settings(), true).1 {
            jobs.entry(variable.name)
                .or_default()
                .push(JobVariableValue {
                    job: job.clone(),
                    value: variable.value.unwrap_or(Value::Null),
                });
        }
    }
    let shown = |value: Value| {
        if values {
            value
        } else {
            Value::String(WITHHELD_SETTING.into())
        }
    };
    let names: BTreeSet<&String> = published
        .values
        .keys()
        .chain(published.declarations.keys())
        .chain(published.target_values.keys())
        .chain(published.readers.keys())
        .chain(jobs.keys())
        .collect();
    let variables: Vec<SelectionVariable> = names
        .into_iter()
        .map(|name| {
            let declaration = published.declarations.get(name);
            SelectionVariable {
                name: name.clone(),
                declared: declaration.is_some() || published.values.contains_key(name),
                description: declaration.and_then(|declared| declared.description.clone()),
                allowed: declaration.and_then(|declared| declared.allowed.clone()),
                project_default: published.values.get(name).cloned().map(shown),
                target_value: published.target_values.get(name).cloned().map(shown),
                jobs: jobs
                    .get(name)
                    .into_iter()
                    .flatten()
                    .map(|set| JobVariableValue {
                        job: set.job.clone(),
                        value: shown(set.value.clone()),
                    })
                    .collect(),
                read_by: published.readers.get(name).map_or(0, BTreeSet::len),
            }
        })
        .collect();
    Ok(SelectionVariables {
        snapshot_id: Some(snapshot.snapshot_id),
        any_readers: published.python_readers.len(),
        variables,
    })
}
