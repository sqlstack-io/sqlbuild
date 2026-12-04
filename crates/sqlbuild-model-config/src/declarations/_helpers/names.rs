//! Declaration and member names: SQL identifiers and canonical resource identities.

use crate::declarations::errors::DeclarationFailure;
use crate::declarations::models::DeclarationSite;
use crate::resource_identities::main::resource_identity_failure::resource_identity_failure;
use crate::sql_values::models::RawSqlValue;
use sqlbuild_core::identifier_text::main::is_ascii_identifier::is_ascii_identifier;

/// `_parse_identifier`: a SQL identifier named `label`.
pub(crate) fn identifier(
    raw: &RawSqlValue,
    file_path: &str,
    label: &str,
) -> Result<String, DeclarationFailure> {
    match raw {
        RawSqlValue::Str(text) if is_ascii_identifier(text) => Ok(text.clone()),
        _ => Err(DeclarationFailure::Parse(format!(
            "{file_path} {label} name must be a SQL identifier"
        ))),
    }
}

/// `_parse_declaration_name`: an identifier that is also a canonical resource identity.
pub(crate) fn declaration_name(
    raw: &RawSqlValue,
    site: DeclarationSite<'_>,
    kind: &str,
) -> Result<String, DeclarationFailure> {
    let name = identifier(raw, site.file_path, kind)?;
    let private = site.model_name.is_some();
    if let Some((corrected, help)) = resource_identity_failure(&name, private) {
        let owner = if private { "model-local" } else { "public" };
        return Err(DeclarationFailure::Identity(
            format!(
                "Invalid {owner} {kind} identity '{name}' in {}; use snake_case '{corrected}'",
                site.file_path
            ),
            help,
        ));
    }
    Ok(name)
}
