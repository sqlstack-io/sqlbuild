//! Names the project configuration folder uses.

/// The `sqlbuild_project.toml` key naming the configuration folder.
pub const CONFIG_DIR_KEY: &str = "config_dir";
/// Each category and the top-level sections its files may hold.
pub(crate) const CATEGORIES: [(&str, &[&str]); 4] = [
    ("connections", &["connections"]),
    ("targets", &["targets"]),
    (
        "defaults",
        &["defaults", "path_defaults", "materialization_defaults"],
    ),
    ("rules", &["rules"]),
];
/// The section whose lists of tables several files may each add to.
pub(crate) const RULES_SECTION: &str = "rules";
/// `[rules]` lists of tables that are joined across files in path order.
pub(crate) const JOINED_RULE_LISTS: [&str; 3] =
    ["rule_ignores", "rule_exceptions", "graph_edge_exceptions"];
/// The extension of a category file.
pub(crate) const TOML_EXTENSION: &str = "toml";
/// What a refusal adds after the project file when a folder file may have written the setting.
pub(crate) const FOLDER_NOTE: &str = " or its config folder";
