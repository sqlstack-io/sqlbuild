//! The run-on vocabulary and the text of its report sections.

pub(crate) const AUTO: &str = "auto";
pub(crate) const LOCAL: &str = "local";
pub(crate) const DUCKDB_ENGINE: &str = "DuckDB";
pub(crate) const WAREHOUSE: &str = "warehouse";
pub(crate) const CANNOT_RUN_LOCALLY_TITLE: &str = "Can't run locally";
pub(crate) const ON_THE_WAREHOUSE_TITLE: &str = "On the warehouse";
pub(crate) const RUNS_ON_LABEL: &str = "runs on";
/// The width the refusal report lays its counts out to when output has no terminal width.
pub(crate) const REPORT_FALLBACK_COLUMNS: usize = 120;
/// What a local item relied on from the project: SQLBabel allowances and overrides.
pub(crate) const RELIED_ON_LABEL: &str = "relied on";
pub(crate) const NOTE_LABEL: &str = "= note:";
pub(crate) const EXPANDED_LABEL: &str = "= expanded from";
pub(crate) const USED_BY_LABEL: &str = "= used by";
/// The help of a cause that has none of its own under `--run-on local`: `run these <items> on the warehouse …`.
pub(crate) const RUN_ELSEWHERE_HELP_PREFIX: &str = "run these ";
pub(crate) const RUN_ELSEWHERE_HELP_SUFFIX: &str = " on the warehouse with --run-on auto";
/// SQLBabel's code for a known difference the project has not allowed.
pub(crate) const KNOWN_DIFFERENCE_CODE: &str = "SBL0008";
/// The category of a refusal DuckDB raised while running converted SQL.
pub(crate) const DUCKDB_ERROR_CATEGORY: &str = "DuckDB internal error";
pub(crate) const FIX_TITLE: &str = "Fix in your SQL";
pub(crate) const ALLOW_TITLE: &str = "Allow a known difference";
pub(crate) const GAP_TITLE: &str = "Tool gaps";
pub(crate) const INTERNAL_TITLE: &str = "Internal errors";
pub(crate) const DEFECT_TITLE: &str = "DuckDB defects";
/// The opening count of items a change to the project would let run locally.
pub(crate) const FIXABLE_LABEL: &str = "fixable in your project";
/// The opening count of items that wait on SQLBabel, SQLBuild or DuckDB.
pub(crate) const NEEDS_TOOLS_LABEL: &str = "needs SQLBabel or SQLBuild";
/// How many causes a summary section lists before it counts the rest.
pub(crate) const SUMMARY_ROWS: usize = 6;
/// How many constructs a row of an unplaced cause names before it counts the rest.
pub(crate) const SUMMARY_CONSTRUCTS: usize = 2;
/// What a repeated note or help says in place of its text: `as for <first cause> above`.
pub(crate) const SAME_AS_PREFIX: &str = "as for ";
pub(crate) const SAME_AS_SUFFIX: &str = " above";
pub(crate) const VERBOSE_HINT: &str = "  Every model a macro expands into: --verbose; every item each place blocks: --json (refusals[].tests).";
