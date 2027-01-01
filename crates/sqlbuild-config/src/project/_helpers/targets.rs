//! Loaders for `[targets]` and `[connections]`.

use crate::project::_helpers::defaults::{
    InheritableField, optional_retention_policy, optional_table_type,
};
use crate::project::_helpers::fields::{
    bool_or_none, coerce_mapping, get, key_name, keyed, object, optional_choice,
    optional_nullable_bool, optional_str, optional_strict_int, optional_text_allowing_empty,
    optional_text_field, string_sequence, text_or_none, value_or_none, variable_values,
};
use crate::project::_helpers::keys::{
    Place, problem_failure, reject_unknown_mapping_keys, validate_allowed_keys,
};
use crate::project::_helpers::sections::{
    cancel_grace, fixed_duration_seconds, item_timeout, run_on,
};
use crate::project::_helpers::values::{int_below, is_int};
use crate::project::constants::{
    ALLOW_MISSING_SECRETS_KEY, BUILD_FUNCTIONS_KEY, CLONE_KEYS, CONCURRENCY_KEY,
    CONFIRMATION_POLICIES, CONTEXT_PLACEHOLDER, DEFAULT_SCHEMA_KEY, ENV_FILE_KEY,
    EXECUTION_LIMIT_KEYS, IGNORE_AUDIT_FAILURES_KEY, JOB_CONCURRENCY_LIMITS_KEY, MAX_FULL_ROWS_KEY,
    MODEL_SINKS_KEY, PAUSE_DYNAMIC_KEY, PLAN_FROM_KEY, PLAN_FROM_SOURCES, PRESERVE_VALUE,
    RETENTION_MATERIALIZATIONS, RUN_TESTS_KEY, SCENARIO_RUN_ON_KEY, SINK_ENABLED_KEY,
    TARGET_CONTROL_KEY, TARGET_KEYS, TEST_RUN_ON_KEY, UNLIMITED_DIFF_FULL_ROWS,
    WAREHOUSE_GROUP_KEYS,
};
use crate::project::errors::ConfigFailure;
use crate::project::models::{Built, ConfigFile};
use crate::project::types::{Entries, Fields, Loaded};
use crate::recall::constants::RECALL_SECTION;
use crate::recall::main::recall_section::recall_section;
use dagnet_discovery::models::ConfigValue;
use dagnet_project::rules::main::check_control::check_control;
use sqlbuild_core::identifier_text::main::is_ascii_identifier::is_ascii_identifier;

/// Policy fields of a target, with the enum each projects to.
const TARGET_POLICIES: [(&str, &str); 3] = [
    ("table_type_downgrade", "TableTypeDowngradePolicy"),
    ("time_travel_retention_decrease", "RetentionDecreasePolicy"),
    ("missing_migration_origin", "MissingMigrationOriginPolicy"),
];

/// One target being loaded: its name and file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TargetPlace<'a> {
    name: &'a str,
    file: ConfigFile,
}

fn none() -> Built {
    Built::Value(ConfigValue::Null)
}

/// `_load_connections`: the `[connections]` table at `label`, the project's or a target's.
pub(crate) fn load_connections(
    payload: Option<&ConfigValue>,
    (file, label): (ConfigFile, &str),
) -> Loaded<Built> {
    let mapping = coerce_mapping(payload, Place { file, label })?;
    let mut loaded: Vec<(String, Built)> = Vec::new();
    for (key, value) in mapping {
        let name = key_name(key);
        if str::trim(name).is_empty() {
            return Err(
                ConfigFailure::at(file, format!("{label} contains an empty name")).within(&[name]),
            );
        }
        let label = format!("{label}.{name}");
        let entries = coerce_mapping(
            Some(value),
            Place {
                file,
                label: &label,
            },
        )
        .map_err(|failure| failure.within(&[name]))?;
        loaded.push((
            name.to_owned(),
            Built::Value(ConfigValue::Map(entries.to_vec())),
        ));
    }
    Ok(Built::Dict(loaded))
}

/// A target's `[targets.<target>.sinks]` at `label`: each model sink's SQLLoad target keys, or `enabled = false` alone.
pub(crate) fn load_model_sinks(
    payload: Option<&ConfigValue>,
    (file, label): (ConfigFile, &str),
) -> Loaded<Built> {
    let mapping = coerce_mapping(payload, Place { file, label })?;
    let mut loaded: Vec<(String, Built)> = Vec::new();
    for (key, value) in mapping {
        let name = key_name(key);
        if !is_ascii_identifier(name) {
            return Err(ConfigFailure::at(
                file,
                format!(
                    "{label} names {name:?}; a sink name is a letter or underscore followed by \
                     letters, digits or underscores"
                ),
            )
            .within(&[name]));
        }
        let label = format!("{label}.{name}");
        let entries = coerce_mapping(
            Some(value),
            Place {
                file,
                label: &label,
            },
        )
        .map_err(|failure| failure.within(&[name]))?;
        match get(entries, SINK_ENABLED_KEY) {
            None | Some(ConfigValue::Bool(true)) => {}
            Some(ConfigValue::Bool(false)) => {
                if let Some((other, _)) = entries
                    .iter()
                    .find(|(other, _)| key_name(other) != SINK_ENABLED_KEY)
                {
                    return Err(ConfigFailure::at(
                        file,
                        format!(
                            "{label} sets enabled = false and {}; a sink switched off on a \
                             target takes no other key, so drop {} or enabled = false",
                            key_name(other),
                            key_name(other)
                        ),
                    )
                    .within(&[name]));
                }
            }
            Some(_) => {
                return Err(ConfigFailure::at(
                    file,
                    format!("{label}.{SINK_ENABLED_KEY} must be true or false"),
                )
                .within(&[name, SINK_ENABLED_KEY]));
            }
        }
        loaded.push((
            name.to_owned(),
            Built::Value(ConfigValue::Map(entries.to_vec())),
        ));
    }
    Ok(Built::Dict(loaded))
}

/// The connections one file's `[recall]` and targets' `recall` tables name, which stay SQLBuild connections.
pub(crate) fn recall_connections(payload: &Entries, file: ConfigFile) -> Loaded<Built> {
    let mut sections: Vec<(String, [&str; 3], &ConfigValue)> = Vec::new();
    if let Some(recall) = get(payload, RECALL_SECTION) {
        sections.push((RECALL_SECTION.to_owned(), [RECALL_SECTION, "", ""], recall));
    }
    for (name, target) in get(payload, "targets")
        .and_then(ConfigValue::as_map)
        .unwrap_or_default()
    {
        if let Some(recall) = target
            .as_map()
            .and_then(|target| get(target, RECALL_SECTION))
        {
            sections.push((
                format!("targets.{}.{RECALL_SECTION}", key_name(name)),
                ["targets", key_name(name), RECALL_SECTION],
                recall,
            ));
        }
    }
    let mut names: Vec<String> = Vec::new();
    for (label, key, recall) in sections {
        let key: Vec<&str> = key.into_iter().filter(|part| !part.is_empty()).collect();
        let section = recall_section(recall, &label)
            .map_err(|message| ConfigFailure::at(file, message).within(&key))?;
        for name in [section.write_connection, section.read_connection]
            .into_iter()
            .flatten()
        {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok(Built::Tuple(names))
}

fn execution_limits(payload: Option<&ConfigValue>, label: &str, file: ConfigFile) -> Loaded<Built> {
    let mapping = coerce_mapping(payload, Place { file, label })?;
    validate_allowed_keys(mapping, &EXECUTION_LIMIT_KEYS, Place { file, label })?;
    let max_models = optional_strict_int(mapping, "max_models")?;
    if max_models
        .as_ref()
        .is_some_and(|number| int_below(number, 1))
    {
        return Err(
            ConfigFailure::at(file, format!("{label}.max_models must be >= 1"))
                .within(&["max_models"]),
        );
    }
    let max_duration = optional_str(mapping, "max_duration")?;
    let seconds = match max_duration.as_deref() {
        None => none(),
        Some(text) => match fixed_duration_seconds(text, false)? {
            Some(seconds) => Built::Value(seconds_value(&seconds)),
            None => {
                return Err(ConfigFailure::at(
                    file,
                    format!("{label}.max_duration must be a positive fixed duration such as '30m'"),
                )
                .within(&["max_duration"]));
            }
        },
    };
    let mut fields: Fields = vec![
        ("max_models", value_or_none(max_models)),
        ("max_duration", text_or_none(max_duration)),
        ("max_duration_seconds", seconds),
        ("remediation", optional_text_field(mapping, "remediation")?),
    ];
    for (key, seconds_key) in [
        ("test_timeout", "test_timeout_seconds"),
        ("scenario_timeout", "scenario_timeout_seconds"),
    ] {
        let (text, seconds) = item_timeout(mapping, key, (label, file), None)?;
        fields.push((key, text));
        fields.push((seconds_key, seconds));
    }
    let (text, seconds) = cancel_grace(mapping, (label, file))?;
    fields.push(("cancel_grace", text));
    fields.push(("cancel_grace_seconds", seconds));
    Ok(object("ExecutionLimitsConfig", fields))
}

/// Whole seconds as a Python integer.
pub(crate) fn seconds_value(seconds: &str) -> ConfigValue {
    seconds.parse::<i64>().map_or_else(
        |_| ConfigValue::BigInteger(seconds.to_owned()),
        ConfigValue::Integer,
    )
}

/// A target's worker limit, which overrides `[settings] concurrency` for that target.
fn target_concurrency(mapping: &Entries, target: TargetPlace<'_>) -> Loaded<Built> {
    let invalid = || {
        ConfigFailure::at(
            target.file,
            format!(
                "targets.{}.concurrency must be an integer >= 1",
                target.name
            ),
        )
        .within(&[CONCURRENCY_KEY])
    };
    let value = optional_strict_int(mapping, CONCURRENCY_KEY).map_err(|_| invalid())?;
    if value.as_ref().is_some_and(|number| int_below(number, 1)) {
        return Err(invalid());
    }
    Ok(value_or_none(value))
}

fn target_connection(mapping: &Entries, target: TargetPlace<'_>) -> Loaded<(Built, Built)> {
    match get(mapping, "connection") {
        None => Ok((Built::Value(ConfigValue::Map(Vec::new())), none())),
        Some(value @ ConfigValue::Map(_)) => Ok((Built::Value(value.clone()), none())),
        Some(ConfigValue::String(text)) if !str::trim(text).is_empty() => Ok((
            Built::Value(ConfigValue::Map(Vec::new())),
            Built::Value(ConfigValue::String(str::trim(text).to_owned())),
        )),
        Some(_) => Err(ConfigFailure::at(
            target.file,
            format!(
                "targets.{}.connection must be a non-empty string or mapping",
                target.name
            ),
        )
        .within(&["connection"])),
    }
}

fn retention_by_materialization(mapping: &Entries, target: TargetPlace<'_>) -> Loaded<Built> {
    let Some(payload @ ConfigValue::Map(_)) = get(mapping, "time_travel_retention") else {
        return Ok(none());
    };
    let label = format!("targets.{}.time_travel_retention", target.name);
    let place = Place {
        file: target.file,
        label: &label,
    };
    let in_retention = |failure: ConfigFailure| failure.within(&["time_travel_retention"]);
    let retention = coerce_mapping(Some(payload), place).map_err(in_retention)?;
    validate_allowed_keys(retention, &RETENTION_MATERIALIZATIONS, place).map_err(in_retention)?;
    let mut loaded: Vec<(String, Built)> = Vec::new();
    for materialization in RETENTION_MATERIALIZATIONS {
        let field_label = format!("{label}.{materialization}");
        let policy = optional_retention_policy(
            retention,
            InheritableField {
                key: materialization,
                label: &field_label,
                allow_inherit: false,
            },
            target.file,
        )
        .map_err(in_retention)?;
        if policy != none() {
            loaded.push((materialization.to_owned(), policy));
        }
    }
    Ok(Built::Dict(loaded))
}

fn retention_default(mapping: &Entries, target: TargetPlace<'_>) -> Loaded<Built> {
    if matches!(
        get(mapping, "time_travel_retention"),
        Some(ConfigValue::Map(_))
    ) {
        return Ok(none());
    }
    let label = format!("targets.{}.time_travel_retention", target.name);
    optional_retention_policy(
        mapping,
        InheritableField {
            key: "time_travel_retention",
            label: &label,
            allow_inherit: false,
        },
        target.file,
    )
}

fn target_policies(mapping: &Entries, target: TargetPlace<'_>) -> Loaded<Fields> {
    TARGET_POLICIES
        .into_iter()
        .map(|(key, class)| match get(mapping, key) {
            None => Ok((key, none())),
            Some(ConfigValue::String(text)) if CONFIRMATION_POLICIES.contains(&text.as_str()) => {
                Ok((key, Built::Enum(class, text.clone())))
            }
            Some(_) => Err(ConfigFailure::at(
                target.file,
                format!(
                    "targets.{}.{key} must be 'deny', 'require_confirmation', or 'allow'",
                    target.name
                ),
            )
            .within(&[key])),
        })
        .collect()
}

/// `load_target_diff`.
fn target_diff(payload: Option<&ConfigValue>, target: TargetPlace<'_>) -> Loaded<Built> {
    let label = format!("targets.{}.diff", target.name);
    let entries = match payload {
        None => return Ok(object("TargetDiffConfig", Vec::new())),
        Some(ConfigValue::Map(entries)) => entries,
        Some(_) => {
            return Err(ConfigFailure::at(
                target.file,
                format!("{label} must be a mapping"),
            ));
        }
    };
    let place = Place {
        file: target.file,
        label: &label,
    };
    reject_unknown_mapping_keys(entries, &[MAX_FULL_ROWS_KEY], place)?;
    let rows = match get(entries, MAX_FULL_ROWS_KEY) {
        None => return Ok(object("TargetDiffConfig", Vec::new())),
        Some(ConfigValue::String(text)) if text == UNLIMITED_DIFF_FULL_ROWS => {
            Built::Value(ConfigValue::String(text.clone()))
        }
        Some(value)
            if is_int(value) && !matches!(value, ConfigValue::Bool(_)) && !int_below(value, 1) =>
        {
            Built::Value(value.clone())
        }
        Some(_) => {
            return Err(ConfigFailure::at(
                target.file,
                format!(
                    "{label}.{MAX_FULL_ROWS_KEY} must be an integer >= 1 or '{UNLIMITED_DIFF_FULL_ROWS}'"
                ),
            ).within(&[MAX_FULL_ROWS_KEY]));
        }
    };
    Ok(object("TargetDiffConfig", vec![("max_full_rows", rows)]))
}

/// `[targets.<t>.warehouses]`: each named warehouse a job, model, command group or `--warehouse` may name, to the real warehouse it means on this target.
fn target_warehouses(payload: Option<&ConfigValue>, target: TargetPlace<'_>) -> Loaded<Built> {
    let label = format!("targets.{}.warehouses", target.name);
    let entries = match payload {
        None => return Ok(Built::Dict(Vec::new())),
        Some(ConfigValue::Map(entries)) => entries,
        Some(_) => {
            return Err(ConfigFailure::at(
                target.file,
                format!("{label} must be a mapping of names to warehouses"),
            ));
        }
    };
    entries
        .iter()
        .map(|(key, value)| {
            let name = key_name(key);
            if !is_ascii_identifier(name) {
                return Err(ConfigFailure::at(
                    target.file,
                    format!("{label} names {name:?}; a warehouse name is a letter or underscore followed by letters, digits or underscores"),
                ).within(&[name]));
            }
            match value {
                ConfigValue::String(text) if !str::trim(text).is_empty() => Ok((
                    name.to_owned(),
                    Built::Value(ConfigValue::String(str::trim(text).to_owned())),
                )),
                _ => Err(ConfigFailure::at(
                    target.file,
                    format!("{label}.{name} must be a non-empty warehouse"),
                ).within(&[name])),
            }
        })
        .collect::<Loaded<Vec<_>>>()
        .map(Built::Dict)
}

/// The target's `build_warehouse`, `query_warehouse` and `sync_warehouse`: names from its `warehouses`, never templates, so compile can check them.
fn group_warehouses(mapping: &Entries, target: TargetPlace<'_>) -> Loaded<Fields> {
    WAREHOUSE_GROUP_KEYS
        .into_iter()
        .map(|key| match get(mapping, key) {
            None => Ok((key, none())),
            Some(ConfigValue::String(text)) if is_ascii_identifier(str::trim(text)) => Ok((
                key,
                Built::Value(ConfigValue::String(str::trim(text).to_owned())),
            )),
            Some(_) => Err(ConfigFailure::at(
                target.file,
                format!(
                    "targets.{}.{key} must name a warehouse from [targets.{}.warehouses], such as \"large\"",
                    target.name, target.name
                ),
            ).within(&[key])),
        })
        .collect()
}

fn validate_target_keys(mapping: &Entries, target: TargetPlace<'_>) -> Result<(), ConfigFailure> {
    let label = format!("targets.{}", target.name);
    let place = Place {
        file: target.file,
        label: &label,
    };
    validate_allowed_keys(mapping, &TARGET_KEYS, place)?;
    if matches!(target.file, ConfigFile::Local)
        && get(mapping, JOB_CONCURRENCY_LIMITS_KEY).is_some()
    {
        return Err(ConfigFailure::at(
            target.file,
            format!("{label}.{JOB_CONCURRENCY_LIMITS_KEY} is project policy; set it in sqlbuild_project.toml"),
        )
        .within(&[JOB_CONCURRENCY_LIMITS_KEY]));
    }
    for key in [ENV_FILE_KEY, ALLOW_MISSING_SECRETS_KEY] {
        if matches!(target.file, ConfigFile::Local) && get(mapping, key).is_some() {
            return Err(ConfigFailure::at(
                target.file,
                format!("{label}.{key} is project configuration; set it in sqlbuild_project.toml"),
            )
            .within(&[key]));
        }
    }
    if let Some(ConfigValue::String(default_schema)) = get(mapping, DEFAULT_SCHEMA_KEY)
        && (default_schema.trim() == PRESERVE_VALUE || default_schema.contains(CONTEXT_PLACEHOLDER))
    {
        return Err(ConfigFailure::at(
            target.file,
            format!(
                "{label}.{DEFAULT_SCHEMA_KEY} must name one schema; it can't be \"preserve\" \
                 or read ${{CTX:...}}"
            ),
        )
        .within(&[DEFAULT_SCHEMA_KEY]));
    }
    if let Some(recall) = get(mapping, RECALL_SECTION) {
        recall_section(recall, &format!("{label}.{RECALL_SECTION}"))
            .map_err(|message| ConfigFailure::at(target.file, message).within(&[RECALL_SECTION]))?;
    }
    if let Some(control) = get(mapping, TARGET_CONTROL_KEY) {
        target_control(control, target)?;
    }
    Ok(())
}

/// `[targets.<target>.control]`, which sign-in commands read from the project file: only the plain-HTTP consent.
fn target_control(control: &ConfigValue, target: TargetPlace<'_>) -> Result<(), ConfigFailure> {
    let label = format!("targets.{}.{TARGET_CONTROL_KEY}", target.name);
    if matches!(target.file, ConfigFile::Local) {
        return Err(ConfigFailure::at(
            target.file,
            format!("{label} is project configuration; set it in sqlbuild_project.toml"),
        )
        .within(&[TARGET_CONTROL_KEY]));
    }
    check_control(control, Some(target.name))
        .map_err(|problem| problem_failure(target.file, problem).within(&[TARGET_CONTROL_KEY]))
}

fn clone_mapping<'a>(mapping: &'a Entries, target: TargetPlace<'_>) -> Loaded<&'a Entries> {
    let label = format!("targets.{}.clone", target.name);
    let place = Place {
        file: target.file,
        label: &label,
    };
    let in_clone = |failure: ConfigFailure| failure.within(&["clone"]);
    let clone = coerce_mapping(get(mapping, "clone"), place).map_err(in_clone)?;
    validate_allowed_keys(clone, &CLONE_KEYS, place).map_err(in_clone)?;
    Ok(clone)
}

fn text_fields(mapping: &Entries) -> Loaded<Fields> {
    [
        "database",
        "schema",
        "loader_schema",
        "default_schema",
        "defer_sources_to",
        "defer_clone_from",
        "defer_preview_to",
    ]
    .into_iter()
    .map(|key| keyed(key, optional_text_field(mapping, key)))
    .collect()
}

fn retention_fields(mapping: &Entries, target: TargetPlace<'_>) -> Loaded<Fields> {
    let table_type_label = format!("targets.{}.default_table_type", target.name);
    let mut fields: Fields = vec![
        (
            "compile_cache",
            bool_or_none(optional_nullable_bool(mapping, "compile_cache")?),
        ),
        ("time_travel_retention", retention_default(mapping, target)?),
        (
            "time_travel_retention_by_materialization",
            retention_by_materialization(mapping, target)?,
        ),
        (
            "owns_time_travel_retention_namespace",
            bool_or_none(optional_nullable_bool(
                mapping,
                "owns_time_travel_retention_namespace",
            )?),
        ),
        (
            "default_table_type",
            optional_table_type(
                mapping,
                InheritableField {
                    key: "default_table_type",
                    label: &table_type_label,
                    allow_inherit: false,
                },
                target.file,
            )?,
        ),
    ];
    fields.extend(target_policies(mapping, target)?);
    Ok(fields)
}

/// One `LocalTargetConfig`'s fields, in the Python loader's evaluation order.
fn local_target(payload: &ConfigValue, target: TargetPlace<'_>) -> Loaded<Fields> {
    let label = format!("targets.{}", target.name);
    let mapping = coerce_mapping(
        Some(payload),
        Place {
            file: target.file,
            label: &label,
        },
    )?;
    validate_target_keys(mapping, target)?;
    let clone = clone_mapping(mapping, target)?;
    let limits_label = format!("targets.{}.execution_limits", target.name);
    let limits = execution_limits(get(mapping, "execution_limits"), &limits_label, target.file)
        .map_err(|failure| failure.within(&["execution_limits"]))?;
    let (connection, connection_name) = target_connection(mapping, target)?;
    let mut fields: Fields = vec![
        ("connection", connection),
        ("connection_name", connection_name),
        (
            "vars",
            variable_values(get(mapping, "vars"), target.file)
                .map_err(|failure| failure.within(&["vars"]))?,
        ),
        (
            "connections",
            load_connections(
                get(mapping, "connections"),
                (target.file, &format!("{label}.connections")),
            )
            .map_err(|failure| failure.within(&["connections"]))?,
        ),
        (
            MODEL_SINKS_KEY,
            load_model_sinks(
                get(mapping, MODEL_SINKS_KEY),
                (target.file, &format!("{label}.{MODEL_SINKS_KEY}")),
            )
            .map_err(|failure| failure.within(&[MODEL_SINKS_KEY]))?,
        ),
    ];
    fields.extend(text_fields(mapping)?);
    fields.extend(retention_fields(mapping, target)?);
    fields.push(("execution_limits", limits));
    fields.push((
        "diff",
        target_diff(get(mapping, "diff"), target).map_err(|failure| failure.within(&["diff"]))?,
    ));
    fields.push((
        "warehouses",
        target_warehouses(get(mapping, "warehouses"), target)
            .map_err(|failure| failure.within(&["warehouses"]))?,
    ));
    fields.extend(group_warehouses(mapping, target)?);
    let clone_fields: Fields = CLONE_KEYS
        .into_iter()
        .map(|key| keyed(key, optional_nullable_bool(clone, key).map(bool_or_none)))
        .collect::<Loaded<Fields>>()
        .map_err(|failure| failure.within(&["clone"]))?;
    fields.push(("clone", object("LocalClonePolicy", clone_fields)));
    fields.push(("concurrency", target_concurrency(mapping, target)?));
    for key in [TEST_RUN_ON_KEY, SCENARIO_RUN_ON_KEY] {
        let label: String = format!("targets.{}", target.name);
        fields.push((key, text_or_none(run_on(mapping, key, &label)?)));
    }
    fields.push((
        IGNORE_AUDIT_FAILURES_KEY,
        bool_or_none(optional_nullable_bool(mapping, IGNORE_AUDIT_FAILURES_KEY)?),
    ));
    fields.push((
        RUN_TESTS_KEY,
        bool_or_none(optional_nullable_bool(mapping, RUN_TESTS_KEY)?),
    ));
    fields.push((
        BUILD_FUNCTIONS_KEY,
        bool_or_none(optional_nullable_bool(mapping, BUILD_FUNCTIONS_KEY)?),
    ));
    fields.push((
        "catalog_connection",
        optional_text_field(mapping, "catalog_connection")?,
    ));
    fields.push((
        "loader_connection",
        optional_text_field(mapping, "loader_connection")?,
    ));
    fields.push((PLAN_FROM_KEY, plan_from(mapping)?));
    fields.push((
        PAUSE_DYNAMIC_KEY,
        bool_or_none(optional_nullable_bool(mapping, PAUSE_DYNAMIC_KEY)?),
    ));
    fields.push((
        ENV_FILE_KEY,
        optional_text_allowing_empty(mapping, ENV_FILE_KEY)?,
    ));
    let allowed_label = format!("targets.{}.{ALLOW_MISSING_SECRETS_KEY}", target.name);
    fields.push((
        ALLOW_MISSING_SECRETS_KEY,
        if matches!(target.file, ConfigFile::Local) {
            text_or_none(None)
        } else {
            Built::Tuple(
                string_sequence(
                    get(mapping, ALLOW_MISSING_SECRETS_KEY),
                    Place {
                        file: target.file,
                        label: &allowed_label,
                    },
                )
                .map_err(|failure| failure.within(&[ALLOW_MISSING_SECRETS_KEY]))?,
            )
        },
    ));
    Ok(fields)
}

/// The target's `plan_from`, or `None` when it leaves the source to another layer.
fn plan_from(mapping: &Entries) -> Loaded<Built> {
    Ok(match get(mapping, PLAN_FROM_KEY) {
        None => text_or_none(None),
        Some(_) => text_or_none(Some(optional_choice(
            mapping,
            PLAN_FROM_KEY,
            &PLAN_FROM_SOURCES,
            PLAN_FROM_SOURCES[0],
        )?)),
    })
}

/// `_load_local_targets`: each target's fields by name.
pub(crate) fn load_target_fields(
    payload: Option<&ConfigValue>,
    file: ConfigFile,
) -> Loaded<Vec<(String, Fields)>> {
    let mapping = coerce_mapping(
        payload,
        Place {
            file,
            label: "targets",
        },
    )?;
    mapping
        .iter()
        .map(|(key, value)| {
            let name = key_name(key);
            keyed(
                name.to_owned(),
                local_target(value, TargetPlace { name, file })
                    .map_err(|failure| failure.within(&[name])),
            )
        })
        .collect()
}

fn project_field(key: &'static str, value: Built) -> Option<(&'static str, Built)> {
    let is_none = value == none();
    match key {
        "clone" => Some((key, project_clone(value))),
        "time_travel_retention_by_materialization" if is_none => {
            Some((key, Built::Dict(Vec::new())))
        }
        "owns_time_travel_retention_namespace" => Some((
            key,
            Built::Value(ConfigValue::Bool(
                value == Built::Value(ConfigValue::Bool(true)),
            )),
        )),
        "table_type_downgrade" | "time_travel_retention_decrease" | "missing_migration_origin"
            if is_none =>
        {
            None
        }
        _ => Some((key, value)),
    }
}

fn project_clone(value: Built) -> Built {
    let Built::Object(_, fields) = value else {
        return value;
    };
    object(
        "ClonePolicy",
        fields
            .into_iter()
            .map(|(key, flag)| {
                (
                    key,
                    Built::Value(ConfigValue::Bool(
                        flag == Built::Value(ConfigValue::Bool(true)),
                    )),
                )
            })
            .collect(),
    )
}

/// `_project_target`: a shared target, with the local-only `None`s resolved to defaults.
pub(crate) fn project_target(fields: Fields) -> Built {
    object(
        "TargetConfig",
        fields
            .into_iter()
            .filter_map(|(key, value)| project_field(key, value))
            .collect(),
    )
}

/// A local target.
pub(crate) fn local_target_config(fields: Fields) -> Built {
    object("LocalTargetConfig", fields)
}
