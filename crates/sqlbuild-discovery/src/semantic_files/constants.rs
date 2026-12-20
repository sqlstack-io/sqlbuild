//! The folder, tables and help text of semantic files.

/// Root of semantic files.
pub const SEMANTIC_DIRECTORY: &str = "semantic";
/// Suffix of semantic files.
pub const SEMANTIC_FILE_SUFFIX: &str = ".toml";
/// The table of metrics across models.
pub const METRIC_TABLE: &str = "metric";
/// The table of curated semantic views.
pub const VIEW_TABLE: &str = "semantic_view";
/// The tables a semantic file may hold.
pub const SEMANTIC_FILE_TABLES: [&str; 2] = [METRIC_TABLE, VIEW_TABLE];
/// The table whose definitions belong in a MODEL header instead.
pub const MODEL_TABLE: &str = "semantic_model";
/// Help for a file below `semantic/` that is not TOML.
pub const NOT_TOML_HELP: &str = "semantic/ holds only TOML semantic files; move other files out, or \
     list semantic/ in extra_paths if the folder belongs to another tool";
/// Help for a malformed metric filter.
pub const FILTER_HELP: &str = "write row conditions as filter = \"...\" or [\"...\"], and a stage's \
     changes as filter = { drop = [...] }, { replace = [...] } or { extend = [...] }";
/// Why `[semantic_model.*]` is refused, and where its definitions go.
pub const MODEL_TABLE_HELP: &str = "declare a model's dimensions and metrics in its MODEL header \
     as semantic (...); semantic files hold only [metric.*] and [semantic_view.*]";
/// The openings of a template expression and statement, which semantic files do not run.
pub const TEMPLATE_OPENS: [&str; 2] = ["{{", "{%"];
/// How to write a value a template would have produced.
pub const TEMPLATE_HELP: &str = "semantic files are not templated: write a project value as \
     @@name, an environment variable as @@ENV:NAME, an enum member as @enum(\"name\").MEMBER, \
     a constant as @const(\"name\"), and the querying caller's value as @@CTX:key";
