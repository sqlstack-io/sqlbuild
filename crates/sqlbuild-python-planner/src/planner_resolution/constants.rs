//! Public constants of planner resolution.

pub(crate) const CURSOR_START: &str = "cursor_start";
/// The backfill action that replays only a duration back from the watermark.
pub(crate) const BOUNDED_BACKFILL: &str = "bounded";

/// The keywords the `maximum_allowed_start` entry requires and accepts.
pub(crate) const MAXIMUM_ALLOWED_START_OPTIONS: (&[&str], &[&str]) = (
    &[
        "discovered_value",
        "cursor_grain",
        "invocation_time",
        "max_ahead",
    ],
    &[],
);

/// The keywords the `resolve_function_sql` entry requires and accepts.
pub(crate) const RESOLVE_FUNCTION_SQL_OPTIONS: (&[&str], &[&str]) = (
    &[
        "dialect",
        "function",
        "model_locations",
        "seed_locations",
        "function_locations",
        "source_map",
        "source_warehouse_columns",
        "star_exclude_keyword",
    ],
    &[],
);
