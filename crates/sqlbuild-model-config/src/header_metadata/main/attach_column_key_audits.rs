//! The column audits and nullability a table's declared keys require.

use crate::errors::ConfigError;
use crate::header_metadata::_helpers::declared_keys::declared_keys;
use crate::header_metadata::_helpers::keys::{argument_text, ensure_audit, key_audit, same_target};
use crate::header_metadata::_helpers::text::Site;
use crate::header_metadata::models::{DeclaredKeys, KeyVocabulary, ParsedColumn};
use crate::types::{AuthoredNode, NodeKind};

/// `columns` with key columns not null and their `not_null`, `unique` and `relationships` audits.
pub fn attach_column_key_audits<N: AuthoredNode>(
    columns: Vec<ParsedColumn<N>>,
    keys: &N,
    vocabulary: &KeyVocabulary<N>,
    (path, label, inherited): (&str, &str, &[String]),
) -> Result<(Vec<ParsedColumn<N>>, DeclaredKeys), ConfigError> {
    let declared: DeclaredKeys = declared_keys(&columns, keys, (path, label, inherited))?;
    let mut attached: Vec<ParsedColumn<N>> = Vec::with_capacity(columns.len());
    for mut column in columns {
        let name: String = column.name.text().unwrap_or_default();
        let site = Site {
            path,
            label,
            column: Some(&name),
        };
        let in_primary: bool = declared
            .primary
            .iter()
            .any(|key| key.eq_ignore_ascii_case(&name));
        if in_primary {
            if column.nullable.as_ref().map(AuthoredNode::kind) == Some(NodeKind::Bool(true)) {
                return Err(site.error(&format!(
                    "column '{name}' is in the primary key, so it cannot set nullable = true"
                )));
            }
            column.nullable = column
                .nullable
                .or_else(|| Some(vocabulary.not_nullable.clone()));
            let not_null = key_audit(&vocabulary.not_null, Vec::new(), vocabulary);
            column.audits = ensure_audit(column.audits, not_null, site, |_| true)?;
        }
        if in_primary && declared.primary.len() == 1 {
            let unique = key_audit(&vocabulary.unique, Vec::new(), vocabulary);
            column.audits = ensure_audit(column.audits, unique, site, |_| true)?;
        }
        if let Some(reference) = column.references.clone() {
            let arguments = vec![
                (vocabulary.to.clone(), reference.to.clone()),
                (vocabulary.field.clone(), reference.field.clone()),
            ];
            let relationships = key_audit(&vocabulary.relationships, arguments, vocabulary);
            column.audits = ensure_audit(column.audits, relationships, site, |audit| {
                same_target(argument_text(audit, &vocabulary.to), reference.to.text())
                    && argument_text(audit, &vocabulary.field)
                        .zip(reference.field.text())
                        .is_some_and(|(authored, field)| authored.eq_ignore_ascii_case(&field))
            })?;
        }
        attached.push(column);
    }
    Ok((attached, declared))
}
