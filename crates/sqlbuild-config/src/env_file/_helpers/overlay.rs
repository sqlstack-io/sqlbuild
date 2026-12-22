//! The overlay and marker a load of the chosen env file gives every process.

use std::collections::BTreeSet;

use chrono::{DateTime, SecondsFormat, Utc};
use std::ffi::OsString;
use std::path::Path;

use dagnet_project::debug_report::models::EnvFileMarker;
use sqlbuild_core::process_environment::constants::ENV_FILE_MARKER_VARIABLE;
use sqlbuild_core::process_environment::main::environment_without_env_file::environment_without_env_file;
use sqlbuild_core::process_environment::main::marker_json::marker_json;
use sqlbuild_core::process_environment::models::EnvironmentOverlay;

use crate::env_file::_helpers::read::{read_pairs, shared_read_warning};
use crate::env_file::errors::EnvFileError;
use crate::env_file::models::EnvFileChoice;
use crate::env_file::types::ChosenPairs;

/// The file's pairs and its permissions warning; `None` pairs when loading is off or an unconfigured file is absent.
pub(crate) fn chosen_pairs(choice: &EnvFileChoice) -> Result<ChosenPairs, EnvFileError> {
    let Some(path) = &choice.path else {
        return Ok((None, None));
    };
    match read_pairs(path, choice)? {
        Some(pairs) => Ok((Some(pairs), shared_read_warning(path, choice))),
        None if choice.configured => Err(EnvFileError::Missing {
            choice: choice.clone(),
        }),
        None => Ok((None, None)),
    }
}

/// Every variable the file sets, and those the inherited environment sets to another value, sorted.
pub(crate) fn taken_variables(
    pairs: Vec<(String, String)>,
) -> (
    Vec<(OsString, OsString)>,
    BTreeSet<String>,
    BTreeSet<String>,
) {
    let inherited: Vec<(OsString, OsString)> = environment_without_env_file();
    let mut set: Vec<(OsString, OsString)> = Vec::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut differing: BTreeSet<String> = BTreeSet::new();
    for (name, value) in pairs {
        if name == ENV_FILE_MARKER_VARIABLE {
            continue;
        }
        let value = OsString::from(value);
        if inherited
            .iter()
            .any(|(inherited, other)| *inherited == *name && *other != value)
        {
            differing.insert(name.clone());
        }
        set.push((OsString::from(&name), value));
        names.insert(name);
    }
    (set, names, differing)
}

/// The overlay: the file's variables, an earlier load's variables this one drops removed unless inherited, and the marker.
pub(crate) fn overlay_with_marker(
    set: Vec<(OsString, OsString)>,
    previous: Vec<String>,
    marker: &EnvFileMarker,
) -> EnvironmentOverlay {
    let inherited: BTreeSet<OsString> = environment_without_env_file()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let mut overlay = EnvironmentOverlay {
        set,
        remove: previous
            .into_iter()
            .filter(|name| !marker.names.contains(name))
            .map(OsString::from)
            .filter(|name| !inherited.contains(name))
            .collect(),
    };
    overlay.set.push((
        OsString::from(ENV_FILE_MARKER_VARIABLE),
        OsString::from(marker_json(marker)),
    ));
    overlay
}

/// When the file at `path` last changed, RFC 3339 in UTC; `None` when it can't be read now.
fn modified_time(path: &Path) -> Option<String> {
    match std::fs::metadata(path).and_then(|metadata| metadata.modified()) {
        Ok(modified) => {
            Some(DateTime::<Utc>::from(modified).to_rfc3339_opts(SecondsFormat::Secs, true))
        }
        Err(_unreadable) => None,
    }
}

/// The marker child processes inherit, so they don't load the same file again.
pub(crate) fn marker_for(
    (project_dir, target): (&Path, Option<&str>),
    choice: &EnvFileChoice,
    (loaded, names, differing): (bool, BTreeSet<String>, BTreeSet<String>),
) -> EnvFileMarker {
    let canonical = project_dir
        .canonicalize()
        .unwrap_or_else(|_| project_dir.to_path_buf());
    EnvFileMarker {
        project_dir: canonical.to_string_lossy().into_owned(),
        target: target.map(str::to_owned),
        path: choice
            .path
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned()),
        loaded,
        modified: choice
            .path
            .as_deref()
            .filter(|_| loaded)
            .and_then(modified_time),
        names: names.into_iter().collect(),
        differing: differing.into_iter().collect(),
    }
}
