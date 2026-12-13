//! Codes the snapshot's worker reports on its own, and how provider consumers run in snapshot nodes.

use crate::project_snapshot::models::RunsIn;

/// The code a node fails with when a provider it uses is missing secrets, as `sqb build` reports it.
pub(crate) const MISSING_SECRET_CODE: &str = "D012";

/// How long a build with only nodes other runs hold waits before asking the server again.
pub(crate) const GRANT_POLL: std::time::Duration = std::time::Duration::from_secs(2);

/// The sensor condition field of `executed_successfully` selectors, as publication names it.
pub(crate) const EXECUTED_SUCCESSFULLY: &str = "executed_successfully";

/// Snapshot node kinds a provider consumer can run inside.
pub(crate) const MODEL_NODE_KIND: &str = "model";
pub(crate) const SOURCE_NODE_KIND: &str = "source";

/// The setting-row field the published providers document leaves out: secret matching reads it, the UI does not.
pub(crate) const SNAPSHOT_HIDDEN_SETTING: &str = "alias";

/// Discovered collections whose items inject providers, the kind each is published as, and where it runs.
pub(crate) const CONSUMERS: [(&str, &str, RunsIn); 8] = [
    ("loader", "loader_functions", RunsIn::SourceLoader),
    ("asset", "asset_functions", RunsIn::Itself),
    ("check", "check_functions", RunsIn::Itself),
    ("hook", "hook_functions", RunsIn::ModelHooks),
    (
        "materialization",
        "materialization_files",
        RunsIn::ModelMaterialization,
    ),
    ("event_exporter", "event_exporters", RunsIn::Itself),
    ("sink", "command_output_sinks", RunsIn::Itself),
    ("discover", "discover_functions", RunsIn::Itself),
];

/// Orchestration code that injects providers but has no discovered record of its usages, as the providers document publishes it.
pub(crate) const SENSOR_CONSUMER: &str = "sensor";
pub(crate) const CALENDAR_CONSUMER: &str = "calendar";

/// Node kinds a clone copies; a clone job selecting any other kind is refused at compile.
pub(crate) const CLONE_NODE_KINDS: [&str; 5] = ["model", "seed", "source", "udf", "table_fn"];

/// The config key holding a model's tags, in `[defaults]`, a `[path_defaults]` entry and a model header.
pub(crate) const TAGS_KEY: &str = "tags";

/// The snapshot kind of each discovered Python node collection whose identity the snapshot records.
pub(crate) const PYTHON_IDENTITY_NODES: [(&str, &str); 3] = [
    ("asset", "asset_functions"),
    ("loader", "loader_functions"),
    ("check", "check_functions"),
];
