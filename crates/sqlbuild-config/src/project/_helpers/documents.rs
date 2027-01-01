//! Read the configuration documents and assemble the project and local configurations.

use crate::project::_helpers::defaults::{
    load_defaults, load_materialization_defaults, load_path_defaults,
};
use crate::project::_helpers::fields::{
    ProjectVariables, coerce_mapping, get, has, object, optional_mapping, optional_str,
    optional_text_allowing_empty, project_variables, require_str, string_sequence, text_or_none,
    variable_values,
};
use crate::project::_helpers::help::{
    Setting, SettingValue, join_helps, setting_help, setting_note,
};
use crate::project::_helpers::keys::{Place, problem_failure, validate_allowed_keys};
use crate::project::_helpers::sections::{
    load_changes, load_constants, load_control, load_cost, load_cursors, load_dbt, load_diff,
    load_dynamic, load_git, load_janitor, load_local_dbt, load_microbatches, load_migrations,
    load_policy_flag, load_review, load_scenario, load_semantic, load_settings, load_snapshots,
    load_testing, setting_overrides,
};
use crate::project::_helpers::sinks::load_sinks;
use crate::project::_helpers::targets::{
    load_connections, load_target_fields, local_target_config, project_target, recall_connections,
};
use crate::project::_helpers::values::is_truthy;
use crate::project::constants::{
    ALLOW_MISSING_SECRETS_KEY, ENV_FILE_KEY, EXTRA_PATHS_KEY, LOCAL_CONFIG_FILENAME,
    LOCAL_EXTRA_KEYS, PARENT_SEGMENT, PROJECT_EXTRA_KEYS, QUERY_CHANGE_TRACKING_KEY,
    REQUIRE_SQL_ANALYSIS_KEY, SHARED_POLICY_SETTINGS, SQL_ANALYSIS_KEY,
};
use crate::project::errors::{ConfigFailure, FailureClass, LoadFailure, MessagePiece};
use crate::project::main::invalid_toml_text::invalid_toml_text;
use crate::project::models::{
    Built, ChangesConfig, ConfigFile, ConfigPaths, ControlConfig, DynamicConfig, GitConfig,
    ReviewConfig,
};
use crate::project::types::{Entries, Fields, Loaded};
use crate::project_files::main::combined_project::combined_project;
use crate::project_files::main::placed_failure::placed_failure;
use crate::project_files::models::CombinedProject;
use crate::project_files::types::{FolderTexts, Origins};
use crate::recall::constants::RECALL_SECTION;
use crate::recall::main::recall_section::recall_section;
use dagnet_discovery::errors::ConfigError;
use dagnet_discovery::models::ConfigValue;
use dagnet_discovery::toml::main::load_toml::load_toml;
use dagnet_project::rules::constants::{LOCAL_KEYS, PROJECT_KEYS};
use dagnet_project::rules::main::job_concurrency_limits::job_concurrency_limits as shared_job_concurrency_limits;
use dagnet_project::rules::models::JobConcurrencyLimits;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_core::constants::SETTINGS_SECTION;
use std::path::Path;

const PROJECT_FILE: ConfigFile = ConfigFile::Project;
const LOCAL_FILE: ConfigFile = ConfigFile::Local;

/// The path of one configuration file.
pub(crate) fn path_of(paths: &ConfigPaths, file: ConfigFile) -> &Path {
    match file {
        ConfigFile::Project => &paths.project,
        ConfigFile::Local => &paths.local,
    }
}

fn invalid_toml(file: ConfigFile, error: &ConfigError) -> ConfigFailure {
    ConfigFailure::at(file, invalid_toml_text(error))
}

/// `_load_toml_mapping`: the top-level table of a TOML file, with the project's configuration folder joined in.
pub(crate) fn load_toml_mapping(
    paths: &ConfigPaths,
    file: ConfigFile,
) -> Result<CombinedProject, LoadFailure> {
    let path = path_of(paths, file);
    if !path.exists() {
        return Err(LoadFailure::Config(ConfigFailure {
            message: vec![
                MessagePiece::Text("Project config not found: ".to_owned()),
                MessagePiece::File(file),
                MessagePiece::Text(
                    ". Run sqb from a sqlbuild project directory or pass --project-dir.".to_owned(),
                ),
            ],
            help: None,
            class: FailureClass::ProjectConfig,
            key: Vec::new(),
        }));
    }
    let bytes = std::fs::read(path).map_err(|error| LoadFailure::Io(file, error))?;
    let text = String::from_utf8(bytes).map_err(|error| LoadFailure::Utf8(error.into_bytes()))?;
    let document =
        load_toml(&text).map_err(|error| LoadFailure::Config(invalid_toml(file, &error)))?;
    if file == ConfigFile::Local {
        return Ok(CombinedProject {
            document,
            origins: Origins::new(),
            files: Vec::new(),
            text,
            folder_texts: FolderTexts::new(),
        });
    }
    let root = path.parent().unwrap_or_else(|| Path::new("."));
    combined_project(root, &text, document)
        .map_err(|message| LoadFailure::Config(ConfigFailure::plain(message)))
}

fn flag(built: &Built, name: &str) -> Option<bool> {
    let Built::Object(_, fields) = built else {
        return None;
    };
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| matches!(value, Built::Value(ConfigValue::Bool(true))))
}

fn tracking_setting(value: bool) -> Setting<'static> {
    Setting {
        file_name: PROJECT_CONFIG_FILENAME,
        section: SETTINGS_SECTION,
        key: QUERY_CHANGE_TRACKING_KEY,
        value: SettingValue::Bool(value),
    }
}

fn reject_untracked_janitor(janitor: &Built, settings: &Built) -> Loaded<()> {
    let enabled = flag(janitor, "enabled") == Some(true);
    let tracked_only = flag(janitor, "delete_tracked_only") == Some(true);
    if !enabled || !tracked_only || flag(settings, QUERY_CHANGE_TRACKING_KEY) != Some(false) {
        return Ok(());
    }
    Err(ConfigFailure::at(
        PROJECT_FILE,
        format!(
            "[janitor] delete_tracked_only = true requires query change tracking; {}",
            setting_note(&tracking_setting(false))
        ),
    )
    .with_help(setting_help(
        "to track which relations SQLBuild created",
        &tracking_setting(true),
    ))
    .within(&["janitor", "delete_tracked_only"]))
}

fn identity(payload: &Entries) -> Loaded<Fields> {
    Ok(vec![
        (
            "name",
            Built::Value(ConfigValue::String(require_str(
                payload,
                "name",
                PROJECT_FILE,
            )?)),
        ),
        (
            "adapter",
            Built::Value(ConfigValue::String(require_str(
                payload,
                "adapter",
                PROJECT_FILE,
            )?)),
        ),
        (
            "default_target",
            text_or_none(optional_str(payload, "default_target")?),
        ),
        (
            "connection",
            Built::Value(optional_mapping(payload, "connection")?),
        ),
        (
            "connections",
            load_connections(get(payload, "connections"), (PROJECT_FILE, "connections"))
                .map_err(|failure| failure.within(&["connections"]))?,
        ),
        (
            "recall_connections",
            recall_connections(payload, PROJECT_FILE)?,
        ),
    ])
}

fn sections(payload: &Entries) -> Loaded<Fields> {
    if get(payload, "settings")
        .and_then(ConfigValue::as_map)
        .is_some_and(|settings| has(settings, ALLOW_MISSING_SECRETS_KEY))
    {
        return Err(ConfigFailure::at(
            PROJECT_FILE,
            format!(
                "cannot set [settings] {ALLOW_MISSING_SECRETS_KEY}; it applies to one machine, \
                 so only {LOCAL_CONFIG_FILENAME} can set it"
            ),
        ).within(&["settings", ALLOW_MISSING_SECRETS_KEY])
        .with_help(format!(
            "move it to {LOCAL_CONFIG_FILENAME}, set SQLBUILD_ALLOW_MISSING_SECRETS=1 in CI, or list \
             the providers whose secrets a target may lack in [targets.<name>] \
             {ALLOW_MISSING_SECRETS_KEY}"
        )));
    }
    let settings: Option<&ConfigValue> = get(payload, "settings");
    let setting_keys: Vec<String> = coerce_mapping(
        settings,
        Place {
            file: PROJECT_FILE,
            label: "settings",
        },
    )
    .map(setting_overrides)
    .unwrap_or_default();
    let mut fields: Fields = vec![
        (
            "settings",
            load_settings(settings, PROJECT_FILE)
                .map_err(|failure| failure.within(&["settings"]))?,
        ),
        ("setting_keys", Built::FrozenSet(setting_keys)),
        (
            "scopes",
            load_policy_flag(
                get(payload, "scopes"),
                ("scopes", "enforce_placement", "ScopesConfig"),
                PROJECT_FILE,
            )
            .map_err(|failure| failure.within(&["scopes"]))?,
        ),
        (
            "references",
            load_policy_flag(
                get(payload, "references"),
                ("references", "enforce_explicit", "ReferencesConfig"),
                PROJECT_FILE,
            )
            .map_err(|failure| failure.within(&["references"]))?,
        ),
        (
            "cost",
            load_cost(get(payload, "cost"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["cost"]))?,
        ),
        (
            "constants",
            load_constants(get(payload, "constants"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["constants"]))?,
        ),
        (
            "cursors",
            load_cursors(get(payload, "cursors"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["cursors"]))?,
        ),
        (
            "microbatches",
            load_microbatches(get(payload, "microbatches"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["microbatches"]))?,
        ),
        (
            "defaults",
            load_defaults(get(payload, "defaults"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["defaults"]))?,
        ),
        (
            "diff",
            load_diff(get(payload, "diff"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["diff"]))?,
        ),
        (
            "materialization_defaults",
            load_materialization_defaults(get(payload, "materialization_defaults"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["materialization_defaults"]))?,
        ),
        (
            "path_defaults",
            load_path_defaults(get(payload, "path_defaults"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["path_defaults"]))?,
        ),
    ];
    let variables: ProjectVariables = project_variables(get(payload, "vars"), PROJECT_FILE)
        .map_err(|failure| failure.within(&["vars"]))?;
    fields.push(("vars", variables.values));
    fields.push(("var_declarations", variables.declarations));
    fields.push((
        "local_test_allow",
        load_testing(get(payload, "testing"), PROJECT_FILE)
            .map_err(|failure| failure.within(&["testing"]))?,
    ));
    Ok(fields)
}

fn targets(payload: &Entries) -> Loaded<Built> {
    Ok(Built::Dict(
        load_target_fields(get(payload, "targets"), PROJECT_FILE)
            .map_err(|failure| failure.within(&["targets"]))?
            .into_iter()
            .map(|(name, fields)| (name, project_target(fields)))
            .collect(),
    ))
}

fn operations(payload: &Entries) -> Loaded<Fields> {
    Ok(vec![
        (
            "janitor",
            load_janitor(get(payload, "janitor"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["janitor"]))?,
        ),
        (
            "migrations",
            load_migrations(get(payload, "migrations"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["migrations"]))?,
        ),
        (
            "snapshots",
            load_snapshots(get(payload, "snapshots"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["snapshots"]))?,
        ),
        (
            "scenario",
            load_scenario(get(payload, "scenario"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["scenario"]))?,
        ),
        (
            "dbt",
            load_dbt(get(payload, "dbt"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["dbt"]))?,
        ),
        (
            "event_sinks",
            load_sinks(get(payload, "event_sinks"), PROJECT_FILE)
                .map_err(|failure| failure.within(&["event_sinks"]))?,
        ),
    ])
}

fn top_level_keys(payload: &Entries) -> Loaded<()> {
    validate_allowed_keys(
        payload,
        &[PROJECT_KEYS, &PROJECT_EXTRA_KEYS].concat(),
        Place {
            file: PROJECT_FILE,
            label: "the top level",
        },
    )
}

fn project_fields(payload: &Entries) -> Loaded<Fields> {
    top_level_keys(payload)?;
    if let Some(recall) = get(payload, RECALL_SECTION) {
        recall_section(recall, RECALL_SECTION).map_err(|message| {
            ConfigFailure::at(PROJECT_FILE, message).within(&[RECALL_SECTION])
        })?;
    }
    load_git(get(payload, "git"), PROJECT_FILE).map_err(|failure| failure.within(&["git"]))?;
    load_review(get(payload, "review"), PROJECT_FILE)
        .map_err(|failure| failure.within(&["review"]))?;
    load_dynamic(get(payload, "dynamic"), PROJECT_FILE)
        .map_err(|failure| failure.within(&["dynamic"]))?;
    load_control(get(payload, "control"), PROJECT_FILE)
        .map_err(|failure| failure.within(&["control"]))?;
    load_changes(get(payload, "changes"), PROJECT_FILE)
        .map_err(|failure| failure.within(&["changes"]))?;
    load_semantic(get(payload, "semantic"), PROJECT_FILE)
        .map_err(|failure| failure.within(&["semantic"]))?;
    job_concurrency_limits(payload)?;
    let mut fields = identity(payload)?;
    fields.extend(sections(payload)?);
    fields.push(("targets", targets(payload)?));
    let operations = operations(payload)?;
    let settings: &Built = fields
        .iter()
        .find(|(name, _)| *name == SETTINGS_SECTION)
        .map(|(_, settings)| settings)
        .ok_or_else(|| ConfigFailure::at(PROJECT_FILE, "the loaded project has no settings"))?;
    reject_untracked_janitor(&operations[0].1, settings)?;
    fields.extend(operations);
    fields.push((
        ENV_FILE_KEY,
        optional_text_allowing_empty(payload, ENV_FILE_KEY)?,
    ));
    fields.push((
        EXTRA_PATHS_KEY,
        Built::Tuple(extra_paths(payload).map_err(|failure| failure.within(&[EXTRA_PATHS_KEY]))?),
    ));
    Ok(fields)
}

/// `load_project_config`: the validated `ProjectConfig`.
pub(crate) fn project_config(paths: &ConfigPaths) -> Result<Built, LoadFailure> {
    Ok(object(
        "ProjectConfig",
        checked_project(paths, project_fields)?,
    ))
}

fn shared_policy_failure(key: &str, value: &ConfigValue) -> ConfigFailure {
    let help = join_helps(&[
        format!("remove {key} from {LOCAL_CONFIG_FILENAME}"),
        setting_help(
            "to change the policy for everyone",
            &Setting {
                file_name: PROJECT_CONFIG_FILENAME,
                section: SETTINGS_SECTION,
                key,
                value: match value {
                    ConfigValue::String(text) => SettingValue::Text(text),
                    _ => SettingValue::Bool(is_truthy(value)),
                },
            },
        ),
    ]);
    ConfigFailure::at(
        LOCAL_FILE,
        format!(
            "cannot set [settings] {key}; it is a shared project policy that only \
             {PROJECT_CONFIG_FILENAME} can set"
        ),
    )
    .with_help(help)
}

fn local_settings(payload: Option<&ConfigValue>) -> Loaded<Fields> {
    let mapping = coerce_mapping(
        payload,
        Place {
            file: LOCAL_FILE,
            label: "settings",
        },
    )?;
    if let Some(key) = SHARED_POLICY_SETTINGS
        .into_iter()
        .find(|key| has(mapping, key))
    {
        let value = get(mapping, key).unwrap_or(&ConfigValue::Null);
        return Err(shared_policy_failure(key, value).within(&[key]));
    }
    let overrides = setting_overrides(mapping);
    Ok(vec![
        ("settings", load_settings(payload, LOCAL_FILE)?),
        ("setting_overrides", Built::FrozenSet(overrides)),
    ])
}

fn local_fields(payload: &Entries) -> Loaded<Fields> {
    validate_allowed_keys(
        payload,
        &[LOCAL_KEYS, &LOCAL_EXTRA_KEYS].concat(),
        Place {
            file: LOCAL_FILE,
            label: "the top level",
        },
    )?;
    if let Some(recall) = get(payload, RECALL_SECTION) {
        recall_section(recall, RECALL_SECTION)
            .map_err(|message| ConfigFailure::at(LOCAL_FILE, message).within(&[RECALL_SECTION]))?;
    }
    let mut fields: Fields = vec![
        ("target", text_or_none(optional_str(payload, "target")?)),
        ("adapter", text_or_none(optional_str(payload, "adapter")?)),
        (
            "connection",
            Built::Value(optional_mapping(payload, "connection")?),
        ),
        (
            "connections",
            load_connections(get(payload, "connections"), (LOCAL_FILE, "connections"))
                .map_err(|failure| failure.within(&["connections"]))?,
        ),
        (
            "recall_connections",
            recall_connections(payload, LOCAL_FILE)?,
        ),
    ];
    let targets: Vec<(String, Built)> = load_target_fields(get(payload, "targets"), LOCAL_FILE)
        .map_err(|failure| failure.within(&["targets"]))?
        .into_iter()
        .map(|(name, target)| (name, local_target_config(target)))
        .collect();
    fields.push(("targets", Built::Dict(targets)));
    fields.extend(
        local_settings(get(payload, "settings"))
            .map_err(|failure| failure.within(&["settings"]))?,
    );
    fields.push((
        "vars",
        variable_values(get(payload, "vars"), LOCAL_FILE)
            .map_err(|failure| failure.within(&["vars"]))?,
    ));
    fields.push((
        "dbt",
        load_local_dbt(get(payload, "dbt"), LOCAL_FILE)
            .map_err(|failure| failure.within(&["dbt"]))?,
    ));
    fields.push((
        "scenario",
        load_scenario(get(payload, "scenario"), LOCAL_FILE)
            .map_err(|failure| failure.within(&["scenario"]))?,
    ));
    Ok(fields)
}

/// `load_local_config`: the validated `LocalConfig`, or the default when the file is absent.
pub(crate) fn local_config(paths: &ConfigPaths) -> Result<Built, LoadFailure> {
    let file = LOCAL_FILE;
    if !path_of(paths, file).exists() {
        return Ok(object("LocalConfig", Vec::new()));
    }
    let local = load_toml_mapping(paths, file)?;
    let payload = local.document.as_map().unwrap_or_default();
    let fields = local_fields(payload).map_err(|failure| placed_failure(&local, file, failure))?;
    Ok(object("LocalConfig", fields))
}

fn require_setting(value: bool) -> Setting<'static> {
    Setting {
        file_name: PROJECT_CONFIG_FILENAME,
        section: SETTINGS_SECTION,
        key: REQUIRE_SQL_ANALYSIS_KEY,
        value: SettingValue::Bool(value),
    }
}

/// `validate_local_sql_analysis_policy` over (required, overridden, enabled) SQL analysis flags.
pub(crate) fn local_sql_analysis_failure(flags: (bool, bool, bool)) -> Option<ConfigFailure> {
    let (required, overridden, enabled) = flags;
    if !required || !overridden || enabled {
        return None;
    }
    let file = LOCAL_FILE;
    let help = join_helps(&[
        format!(
            "remove {SQL_ANALYSIS_KEY} from [settings] in {LOCAL_CONFIG_FILENAME}; to skip SQL \
             analysis for one run, use `--no-sql-analysis`"
        ),
        setting_help(
            "to allow turning SQL analysis off locally",
            &require_setting(false),
        ),
    ]);
    Some(
        ConfigFailure::at(
            file,
            format!(
                "turns SQL analysis off with [settings] {SQL_ANALYSIS_KEY} = false, which this \
                 project does not allow; {}",
                setting_note(&require_setting(true))
            ),
        )
        .with_help(help),
    )
}

/// `check` over the joined project document, its rejection placed where the setting was written.
fn checked_project<T>(
    paths: &ConfigPaths,
    check: impl FnOnce(&Entries) -> Loaded<T>,
) -> Result<T, LoadFailure> {
    let project = load_toml_mapping(paths, PROJECT_FILE)?;
    let payload = project.document.as_map().unwrap_or_default();
    Ok(check(payload).map_err(|failure| placed_failure(&project, PROJECT_FILE, failure))?)
}

/// One section of `sqlbuild_project.toml`, validated as project loading validates it.
fn project_section<T>(
    paths: &ConfigPaths,
    section: &str,
    load: fn(Option<&ConfigValue>, ConfigFile) -> Loaded<T>,
) -> Result<T, LoadFailure> {
    checked_project(paths, |payload| {
        load(get(payload, section), PROJECT_FILE).map_err(|failure| failure.within(&[section]))
    })
}

/// `[job_concurrency_limits]` and each target's limits, checked by the shared project rules; a target may only change a declared job concurrency limit.
fn job_concurrency_limits(payload: &Entries) -> Loaded<JobConcurrencyLimits> {
    shared_job_concurrency_limits(&ConfigValue::Map(payload.to_vec())).map_err(|problem| {
        let path: String = problem.path.clone();
        problem_failure(PROJECT_FILE, problem).within(&path.split('.').collect::<Vec<&str>>())
    })
}

/// `[job_concurrency_limits]` of `sqlbuild_project.toml` and every target's limits.
pub(crate) fn job_concurrency_limits_config(
    paths: &ConfigPaths,
) -> Result<JobConcurrencyLimits, LoadFailure> {
    checked_project(paths, job_concurrency_limits)
}

/// `[git]` of `sqlbuild_project.toml`.
pub(crate) fn git_config(paths: &ConfigPaths) -> Result<GitConfig, LoadFailure> {
    project_section(paths, "git", load_git)
}

/// Refuse unknown top-level keys of `sqlbuild_project.toml` without loading its sections.
pub(crate) fn project_top_level_keys(paths: &ConfigPaths) -> Result<(), LoadFailure> {
    checked_project(paths, top_level_keys)
}

/// `[control]` of `sqlbuild_project.toml`.
pub(crate) fn control_config(paths: &ConfigPaths) -> Result<ControlConfig, LoadFailure> {
    project_section(paths, "control", load_control)
}

/// `[changes]` of `sqlbuild_project.toml`.
pub(crate) fn changes_config(paths: &ConfigPaths) -> Result<ChangesConfig, LoadFailure> {
    project_section(paths, "changes", load_changes)
}

/// `[dynamic]` of `sqlbuild_project.toml`.
pub(crate) fn dynamic_config(paths: &ConfigPaths) -> Result<DynamicConfig, LoadFailure> {
    project_section(paths, "dynamic", load_dynamic)
}

/// `[review]` of `sqlbuild_project.toml`.
pub(crate) fn review_config(paths: &ConfigPaths) -> Result<ReviewConfig, LoadFailure> {
    project_section(paths, "review", load_review)
}

/// `extra_paths`: the relative entries inside the project that the layout check allows.
fn extra_paths(payload: &Entries) -> Loaded<Vec<String>> {
    let paths: Vec<String> = string_sequence(
        get(payload, EXTRA_PATHS_KEY),
        Place {
            file: PROJECT_FILE,
            label: EXTRA_PATHS_KEY,
        },
    )?;
    for path in &paths {
        let normalized: String = path.replace('\\', "/");
        let escapes: bool = normalized.starts_with('/')
            || normalized.contains(':')
            || normalized.split('/').any(|part| part == PARENT_SEGMENT)
            || normalized.trim_matches('/').is_empty();
        if escapes {
            return Err(ConfigFailure::at(
                PROJECT_FILE,
                format!(
                    "{EXTRA_PATHS_KEY} entry '{path}' must be a path relative to the project \
                     directory, inside it"
                ),
            ));
        }
    }
    Ok(paths)
}
