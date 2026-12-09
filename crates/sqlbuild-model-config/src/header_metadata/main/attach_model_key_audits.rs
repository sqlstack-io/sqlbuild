//! The model audits a `keys` block's composite primary key and its foreign keys require.

use crate::errors::ConfigError;
use crate::header_metadata::_helpers::keys::{argument_text, ensure_audit, key_audit, same_target};
use crate::header_metadata::_helpers::text::{Site, entry};
use crate::header_metadata::constants::{
    FOREIGN_COLUMNS_ENTRY, FOREIGN_FIELDS_ENTRY, KEYS_FOREIGN_ENTRY, KEYS_PRIMARY_ENTRY,
    REFERENCES_TARGET_ARGUMENT,
};
use crate::header_metadata::models::{KeyVocabulary, ParsedAudit};
use crate::types::{AuthoredNode, NodeKind};

/// `audits` with `unique_combination` and `relationships_combination` for a checked `keys` block.
pub fn attach_model_key_audits<N: AuthoredNode>(
    mut audits: Vec<ParsedAudit<N>>,
    keys: &N,
    vocabulary: &KeyVocabulary<N>,
    (path, label): (&str, &str),
) -> Result<Vec<ParsedAudit<N>>, ConfigError> {
    if keys.kind() != NodeKind::Map {
        return Ok(audits);
    }
    let site = Site {
        path,
        label,
        column: None,
    };
    let block: Vec<(N, N)> = keys.entries();
    if let Some(primary) = entry(&block, KEYS_PRIMARY_ENTRY)
        && primary.items().len() > 1
    {
        let listed: String = primary.python_str();
        let wanted = key_audit(
            &vocabulary.unique_combination,
            vec![(vocabulary.columns.clone(), primary.clone())],
            vocabulary,
        );
        audits = ensure_audit(audits, wanted, site, |audit| {
            argument_text(audit, &vocabulary.columns).is_some_and(|text| text == listed)
        })?;
    }
    let foreign: Vec<N> = entry(&block, KEYS_FOREIGN_ENTRY)
        .map(AuthoredNode::items)
        .unwrap_or_default();
    for item in foreign {
        let entries: Vec<(N, N)> = item.entries();
        let (Some(columns), Some(to), Some(fields)) = (
            entry(&entries, FOREIGN_COLUMNS_ENTRY),
            entry(&entries, REFERENCES_TARGET_ARGUMENT),
            entry(&entries, FOREIGN_FIELDS_ENTRY),
        ) else {
            continue;
        };
        let listed: String = columns.python_str();
        let wanted = key_audit(
            &vocabulary.relationships_combination,
            vec![
                (vocabulary.columns.clone(), columns.clone()),
                (vocabulary.to.clone(), to.clone()),
                (vocabulary.fields.clone(), fields.clone()),
            ],
            vocabulary,
        );
        audits = ensure_audit(audits, wanted, site, |audit| {
            argument_text(audit, &vocabulary.columns).is_some_and(|text| text == listed)
                && same_target(argument_text(audit, &vocabulary.to), to.text())
        })?;
    }
    Ok(audits)
}
