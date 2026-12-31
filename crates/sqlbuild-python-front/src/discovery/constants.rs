//! Public constants of discovery.

use crate::discovery::_helpers::records::getters::read_native_directory_snapshot;
use crate::discovery::_helpers::records::getters::read_native_model_file;
use crate::discovery::_helpers::snapshots::native_classes::NativeDirectorySnapshot;
use crate::discovery::models::NativeModelFile;
use sqlbuild_python_base::records::main::registry::class_of::class_of;
use sqlbuild_python_base::records::models::GetterEntry;

/// Private compile records omit execution metadata. A graph built from them must not recreate it.
pub const COMPILE_ONLY_NODE: &str = "compile_only_node";

/// The `BuildRuntimeParams` field and target setting that pause dynamic models for a whole build.
pub const PAUSE_DYNAMIC: &str = "pause_dynamic";

/// The fields a SQL hook entry reports, in output order.
pub const SQL_HOOK_OUTPUT_FIELDS: [&str; 6] = [
    "statement",
    "name",
    "relative_path",
    "definition_sql",
    "kwargs",
    "description",
];

/// The flag of the static commands that lets them compile without provider secrets.
pub(crate) const ALLOW_MISSING_SECRETS_FLAG: &str = "--allow-missing-secrets";

/// The environment variable that sets `--allow-missing-secrets`.
pub const ALLOW_MISSING_SECRETS_ENV: &str = "SQLBUILD_ALLOW_MISSING_SECRETS";

/// The `[settings]` key of `sqlbuild_local.toml` that sets `--allow-missing-secrets`.
pub const ALLOW_MISSING_SECRETS_SETTING: &str = "allow_missing_secrets";

/// Environment values that switch a boolean `SQLBUILD_*` variable on.
pub const TRUE_ENV_VALUES: [&str; 4] = ["1", "on", "true", "yes"];

/// The getter readers of this module's native pyclasses.
pub const GETTERS: &[GetterEntry] = &[
    GetterEntry {
        class: class_of::<NativeModelFile>,
        read: read_native_model_file,
    },
    GetterEntry {
        class: class_of::<NativeDirectorySnapshot>,
        read: read_native_directory_snapshot,
    },
];
/// The extra-paths line every D018 help ends with.
pub(crate) const LAYOUT_EXTRA_PATHS_HELP: &str =
    "or list it in extra_paths in sqlbuild_project.toml if it belongs here on purpose";
/// The indent that lines a D018 help continuation up under the first help line.
pub(crate) const LAYOUT_HELP_CONTINUATION: &str = "\n          ";
/// The prefix of a further D018 help line.
pub(crate) const LAYOUT_HELP_LINE: &str = "\n  = help: ";

/// The note `sqb compile --manifest` prints when a model's semantics cannot be read for `target/semantic.json`.
pub(crate) const UNWRITTEN_NOTE_PREFIX: &str =
    "note: target/semantic.json isn't written: the semantic block of model ";
pub(crate) const UNWRITTEN_NOTE_SUFFIX: &str =
    " can't be read before compile, as when its keys name a model_schema's columns";
/// The tag on every model generated from a semantic view's export, so `--select tag:sqlmetric_export` builds them all.
pub(crate) const EXPORT_TAG: &str = "sqlmetric_export";
/// The adapters whose SQL SQLMetric writes an export in.
pub(crate) const EXPORT_ADAPTERS: [&str; 2] = ["duckdb", "motherduck"];
/// The name `read_sqlbuild` gives the semantic document in its messages.
pub(crate) const SEMANTIC_DOCUMENT_PATH: &str = "target/semantic.json";
