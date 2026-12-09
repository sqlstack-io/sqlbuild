//! The config nodes generated key audits are built from.

use crate::config_values::models::ConfigNode;
use crate::header_metadata::constants::{
    COMPOSITE_RELATIONSHIPS_AUDIT_NAME, COMPOSITE_UNIQUE_AUDIT_NAME, FOREIGN_COLUMNS_ENTRY,
    FOREIGN_FIELDS_ENTRY, KEY_AUDIT_SEVERITY, NOT_NULL_AUDIT_NAME, REFERENCES_FIELD_ARGUMENT,
    REFERENCES_TARGET_ARGUMENT, RELATIONSHIPS_AUDIT_NAME, UNIQUE_AUDIT_NAME,
};
use crate::header_metadata::models::KeyVocabulary;

/// The audit names, argument names, severity and `nullable false` a key audit uses.
#[must_use]
pub fn key_vocabulary<H>() -> KeyVocabulary<ConfigNode<H>> {
    let text = |value: &str| ConfigNode::Str(value.to_owned());
    KeyVocabulary {
        not_null: text(NOT_NULL_AUDIT_NAME),
        unique: text(UNIQUE_AUDIT_NAME),
        relationships: text(RELATIONSHIPS_AUDIT_NAME),
        composite_unique: text(COMPOSITE_UNIQUE_AUDIT_NAME),
        composite_relationships: text(COMPOSITE_RELATIONSHIPS_AUDIT_NAME),
        to: text(REFERENCES_TARGET_ARGUMENT),
        field: text(REFERENCES_FIELD_ARGUMENT),
        columns: text(FOREIGN_COLUMNS_ENTRY),
        fields: text(FOREIGN_FIELDS_ENTRY),
        error: text(KEY_AUDIT_SEVERITY),
        not_nullable: ConfigNode::Bool(false),
    }
}
