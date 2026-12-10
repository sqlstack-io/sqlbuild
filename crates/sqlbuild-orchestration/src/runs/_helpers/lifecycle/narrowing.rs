//! A run's narrowing, backfill window and settings are read from its frozen request, and nothing else of that request is returned.

use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

use serde_json::Value;

use crate::runs::_helpers::lifecycle::pinned_jobs::build_settings;

use crate::runs::models::{RunCommand, RunNarrowing, RunWindow, RunWork, StaleRead};

/// The narrowing of a stored frozen request, which reruns copy, or of an already projected record.
pub(crate) fn frozen_narrowing<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RunNarrowing>, D::Error> {
    let fields = frozen_field(deserializer, "narrowing")?;
    let tokens = |name: &str| -> Vec<String> {
        fields
            .get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|token| token.as_str().map(str::to_owned))
            .collect()
    };
    let narrowing = RunNarrowing {
        select: tokens("select"),
        exclude: tokens("exclude"),
    };
    Ok((!narrowing.select.is_empty() || !narrowing.exclude.is_empty()).then_some(narrowing))
}

/// The backfill window of a stored frozen request, or of an already projected record: a stored request always has its run ID, and a projected window never does.
pub(crate) fn frozen_window<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RunWindow>, D::Error> {
    let value: Value = frozen(deserializer)?;
    let window: &Value = match value.get("window") {
        Some(window) => window,
        None if value.get("run_id").is_none() => &value,
        None => return Ok(None),
    };
    if window.is_null() {
        return Ok(None);
    }
    serde_json::from_value(window.clone())
        .map(Some)
        .map_err(serde::de::Error::custom)
}

/// The build-wide settings a run applies, its own then those its pinned jobs give, from its stored frozen request, which always has its run ID, or of an already projected record, which is the settings alone.
pub(crate) fn frozen_settings<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Value>, D::Error> {
    let value: Value = frozen(deserializer)?;
    let map = |value: Option<&Value>| -> BTreeMap<String, Value> {
        value
            .and_then(Value::as_object)
            .map(|fields| {
                fields
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    if value.get("run_id").is_none() {
        return Ok(map(Some(&value)));
    }
    Ok(build_settings((
        &map(value.get("settings")),
        &map(value.get("job_settings")),
    )))
}

/// A member's stale inputs from its stored frozen request, or of an already projected record.
pub(crate) fn frozen_stale_reads<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<StaleRead>, D::Error> {
    let reads = frozen_field(deserializer, "stale_reads")?;
    if !reads.is_array() {
        return Ok(Vec::new());
    }
    serde_json::from_value(reads).map_err(serde::de::Error::custom)
}

/// The member attempt of a stored frozen request, or of an already projected record.
pub(crate) fn frozen_member_attempt<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u8>, D::Error> {
    frozen_field(deserializer, "member_attempt")?
        .as_u64()
        .map(|attempt| u8::try_from(attempt).map_err(serde::de::Error::custom))
        .transpose()
}

/// The command tokens of a stored authored request, or of an already projected record; `None` when the request has none.
pub(crate) fn authored_command<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error> {
    let value: Value = frozen(deserializer)?;
    let command: &Value = value
        .get("request")
        .and_then(|request| request.get("command"))
        .unwrap_or(&value);
    Ok(command.as_array().and_then(|tokens| {
        tokens
            .iter()
            .map(|token| token.as_str().map(str::to_owned))
            .collect()
    }))
}

/// What a stored frozen request does, from its command and a clone's origin, or an already projected record's; a request without a command builds.
pub(crate) fn frozen_work<'de, D: Deserializer<'de>>(deserializer: D) -> Result<RunWork, D::Error> {
    let value: Value = frozen(deserializer)?;
    if value.get("run_id").is_none() {
        return serde_json::from_value(value).map_err(serde::de::Error::custom);
    }
    let command: RunCommand = match value.get("command") {
        Some(command) => {
            serde_json::from_value(command.clone()).map_err(serde::de::Error::custom)?
        }
        None => RunCommand::Build,
    };
    Ok(RunWork {
        command,
        clone_from: (command == RunCommand::Clone)
            .then(|| value["settings"]["from_target"].as_str().map(str::to_owned))
            .flatten(),
    })
}

/// One field of a stored frozen request, or the whole value when it is an already projected record without that field.
fn frozen_field<'de, D: Deserializer<'de>>(deserializer: D, name: &str) -> Result<Value, D::Error> {
    let mut value: Value = frozen(deserializer)?;
    Ok(value.get_mut(name).map(Value::take).unwrap_or(value))
}

/// A JSON column, which SQLite returns as text and PostgreSQL as JSON.
fn frozen<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Value, D::Error> {
    let value: Value = Option::<Value>::deserialize(deserializer)?.unwrap_or(Value::Null);
    Ok(match value {
        Value::String(text) => serde_json::from_str(&text).unwrap_or(Value::Null),
        other => other,
    })
}
