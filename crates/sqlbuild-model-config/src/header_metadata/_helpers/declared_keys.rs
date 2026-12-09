//! A table's primary and foreign keys from its columns' `key`/`references` and its `keys` block.

use crate::errors::ConfigError;
use crate::header_metadata::_helpers::keys::{block_entries, foreign_keys, primary_key};
use crate::header_metadata::_helpers::text::Site;
use crate::header_metadata::models::{DeclaredKeys, ParsedColumn};
use crate::types::AuthoredNode;

/// The keys `columns` and the `keys` block declare; `inherited` names the bound schema's columns.
pub(crate) fn declared_keys<N: AuthoredNode>(
    columns: &[ParsedColumn<N>],
    keys: &N,
    (path, label, inherited): (&str, &str, &[String]),
) -> Result<DeclaredKeys, ConfigError> {
    let site = Site {
        path,
        label,
        column: None,
    };
    let declared: Vec<String> = columns
        .iter()
        .map(|column| column.name.text().unwrap_or_default())
        .chain(inherited.iter().cloned())
        .collect();
    let block: Vec<(N, N)> = block_entries(keys, site)?;
    Ok(DeclaredKeys {
        primary: primary_key(columns, &declared, &block, site)?,
        foreign: foreign_keys(columns, &declared, &block, site)?,
    })
}
