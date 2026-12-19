//! The text a canonical set member is ordered by.

use dagnet_core::json::errors::JsonEmitError;
use dagnet_core::json::main::dumps::dumps;
use dagnet_core::json::models::{JsonDialect, JsonValue, StdlibJsonOptions};

/// `json.dumps(item, sort_keys=True)`.
pub fn canonical_sort_text(item: &JsonValue) -> Result<String, JsonEmitError> {
    dumps(
        item,
        &JsonDialect::Stdlib(StdlibJsonOptions {
            sort_keys: true,
            ..StdlibJsonOptions::new(None)
        }),
    )
}
