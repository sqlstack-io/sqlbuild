//! Whether a declared column type and a warehouse-listed one name the type the engine stores.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::{AnalysisRoute, TypeMatch};
use crate::type_system::main::same_type::same_type;

/// Whether `declared` and `listed` are one stored type in `dialect`, its defaults and synonyms met; a dialect's own type match decides first (ClickHouse: a declared BIGINT is a listed `Nullable(Int64)`).
#[must_use]
pub fn same_column_type(dialect: Option<&str>, declared: &str, listed: &str) -> bool {
    if declared.trim().eq_ignore_ascii_case(listed.trim()) {
        return true;
    }
    let AnalysisRoute::Native(native) = analysis_route(dialect) else {
        return false;
    };
    if matches!(
        native.type_match(declared, Some(listed), false),
        TypeMatch::Compared {
            same_type: true,
            ..
        }
    ) {
        return true;
    }
    let (Some(declared), Some(listed)) = (
        native.normalize_type(declared),
        native.normalize_type(listed),
    ) else {
        return false;
    };
    native.same_type(&declared, &listed) || same_type(&declared, &listed, native.name())
}
