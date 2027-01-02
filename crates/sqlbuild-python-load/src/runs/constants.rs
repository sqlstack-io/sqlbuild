//! What a load's threads need.

/// The stack every thread of a load runs on: a debug build's load goes deeper than Tokio's 2 MiB default.
pub(crate) const LOAD_STACK_BYTES: usize = 8 * 1024 * 1024;
/// How `sqlload plan`'s closing summary line starts.
pub(crate) const PLAN_SUMMARY_MARKS: [&str; 2] = ["\u{2713} Plan", "\u{2717} Plan"];
/// How a section names the `sqlload` command that runs it, right-aligned after two spaces.
pub(crate) const SQLLOAD_COMMAND: &str = "  sqlload ";
/// What a loader's host answers for `rename`: a loader names its columns on the source it fills.
pub(crate) const RENAME_PROBLEM: &str =
    "a @loader takes no rename function; name its columns on the source it fills";
/// A table whose destination reads its files where they lie, so no row passes through the loader.
pub(crate) const IN_PLACE_ROUTE: &str = "in place";
/// A files table whose files pass through the loader: SQLLoad reads them, or copies them to the destination's stage first.
pub(crate) const LOADER_ROUTE: &str = "through the loader";
/// Why a table SQLLoad planned and left unblocked fails when its load reports no outcome.
pub(crate) const NO_OUTCOME: &str =
    "SQLLoad planned this table but reported no outcome for it, so nothing was loaded";
/// How SQLLoad starts each reason a full `replace` can't drop a column its model no longer has, because a key or another column of the table uses it.
pub(crate) const DROP_REFUSAL_PREFIX: &str = "cannot drop column ";
