//! Decode the same immutable declaration documents at publication and execution boundaries, and check what a location publishes.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::declarations::models::Definitions;
use dagnet_server::declarations::models::PublishedDeclarations;

use crate::snapshots::constants::DECLARATIONS_DOCUMENT;

use dagnet_store::store::errors::ControlError;

fn document<T: DeserializeOwned>(
    documents: &BTreeMap<String, Value>,
    name: &str,
) -> Result<BTreeMap<String, T>, String> {
    documents.get(name).map_or_else(
        || Ok(BTreeMap::new()),
        |value| serde_json::from_value(value.clone()).map_err(|error| format!("{name}: {error}")),
    )
}

/// The declarations document in `documents`; empty for a snapshot published without one.
pub(crate) fn decode_declarations(
    documents: &BTreeMap<String, Value>,
) -> Result<PublishedDeclarations, ControlError> {
    documents.get(DECLARATIONS_DOCUMENT).map_or_else(
        || Ok(PublishedDeclarations::default()),
        |value| {
            serde_json::from_value(value.clone()).map_err(|error| {
                ControlError::Invalid(format!("{DECLARATIONS_DOCUMENT} document: {error}"))
            })
        },
    )
}

/// The declarations in `documents`, or why one of them does not decode.
pub(crate) fn decode_definitions(
    documents: &BTreeMap<String, Value>,
) -> Result<Definitions, String> {
    let mut definitions = Definitions {
        jobs: document(documents, "jobs")?,
        groups: document(documents, "groups")?,
        calendar_renewals: document(documents, "calendar_renewals")?,
        roles: documents.get("roles").cloned(),
        ..Definitions::default()
    };
    for (name, value) in document::<Value>(documents, "triggers")? {
        if value.get("function").is_some() {
            definitions.sensors.insert(
                name,
                serde_json::from_value(value).map_err(|error| format!("triggers: {error}"))?,
            );
        } else {
            definitions.triggers.insert(
                name,
                serde_json::from_value(value).map_err(|error| format!("triggers: {error}"))?,
            );
        }
    }
    Ok(definitions)
}
