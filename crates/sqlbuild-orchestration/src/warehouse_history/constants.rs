//! Limits of the warehouse history reads.

/// The newest results of each check whose outcomes the check list reports.
pub(crate) const RECENT_CHECK_OUTCOMES: i64 = 20;
/// The most groups one batch of daily cost series may ask for.
pub const COST_SERIES_GROUPS: usize = 200;
/// The price source of dollars from the project's `[cost] usd_per_credit`.
pub(crate) const CONFIG_PRICE_SOURCE: &str = "config";
/// The price source of the list price for the account's region: an estimate.
pub(crate) const LIST_PRICE_SOURCE: &str = "list_price";
/// The source of a total whose rows were priced from different sources, none an estimate.
pub(crate) const MIXED_PRICE_SOURCE: &str = "mixed";

/// The invocation event that records a worker phase, such as `compiled`.
pub(crate) const INVOCATION_PHASE_EVENT: &str = "invocation_phase";

/// What a built-in check's count counts, by definition name, one and many: the rows its query returns.
pub(crate) const BUILTIN_CHECK_ROWS: [(&str, (&str, &str)); 4] = [
    (
        "accepted_values",
        (
            "row with a value not accepted",
            "rows with a value not accepted",
        ),
    ),
    ("not_null", ("row with a null", "rows with a null")),
    ("relationships", ("row with no match", "rows with no match")),
    ("unique", ("duplicated value", "duplicated values")),
];

/// What any other check's count counts.
pub(crate) const CHECK_ROWS: (&str, &str) = ("failing row", "failing rows");
/// Runs whose Recall facts one statement reads; each adds up to three terms to the invocation filter, under SQLite's expression depth of 1,000.
pub(crate) const FAILURE_RUNS_PER_STATEMENT: usize = 250;
/// The most nodes one node-error read asks for.
pub(crate) const MAX_NODE_ERRORS_PER_READ: usize = 100;
