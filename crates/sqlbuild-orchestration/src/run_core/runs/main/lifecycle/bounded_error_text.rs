//! `bounded_error_text`: a stored error text, redacted as it is read.

use dagnet_core::redaction::main::redact_error_text::redact_error_text;
use serde::{Deserialize, Deserializer};

pub(crate) fn bounded_error_text<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.map(|text| redact_error_text(&text)))
}
