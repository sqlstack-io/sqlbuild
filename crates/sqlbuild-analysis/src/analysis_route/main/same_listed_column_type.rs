//! Whether a declared column type is the one a warehouse catalog lists, when the catalog leaves out timestamp precision.

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::main::same_column_type::same_column_type;
use crate::analysis_route::models::AnalysisRoute;
use crate::type_system::models::{NormalizedType, TypeFamily};

/// Whether `declared` is the type a catalog lists as `listed` in `dialect`: a listed time or timestamp that states no precision says nothing about it, as Snowflake's and PostgreSQL's column listings state none.
#[must_use]
pub fn same_listed_column_type(dialect: Option<&str>, declared: &str, listed: &str) -> bool {
    if same_column_type(dialect, declared, listed) {
        return true;
    }
    let (Some(open), Some(close)) = (declared.find('('), declared.rfind(')')) else {
        return false;
    };
    if listed.contains('(') || close < open {
        return false;
    }
    let AnalysisRoute::Native(native) = analysis_route(dialect) else {
        return false;
    };
    let temporal: bool =
        native
            .normalize_type(declared)
            .is_some_and(|normalized: NormalizedType| {
                normalized.family == TypeFamily::Timestamp
                    || normalized.normalized_name.starts_with("TIME")
            });
    let without_precision: String = format!("{}{}", &declared[..open], &declared[close + 1..]);
    temporal && same_column_type(dialect, without_precision.trim(), listed)
}
