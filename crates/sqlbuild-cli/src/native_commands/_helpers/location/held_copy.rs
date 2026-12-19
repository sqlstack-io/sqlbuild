//! The plan copy a location holds: one file per target, replaced by each newer copy it reads, and pinned by each plan that reads it.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::warehouse_metadata::models::PreviewCopy;

use crate::native_commands::models::{HeldCopy, LocationServe, PinnedCopy};

/// The location's one held copy; the runtime holds the state built from it under the same version.
pub(crate) static HELD_COPY: Mutex<Option<HeldCopy>> = Mutex::new(None);

/// One slot refreshes the location's copy at a time. The next slot validates the resulting version with its own lease.
pub(crate) static COPY_REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The held copy of this target and generation, when it also has consumption a plan needs.
pub(crate) fn held_copy(
    held: &Mutex<Option<HeldCopy>>,
    (target, generation): (&str, i64),
    consumption: bool,
) -> Option<HeldCopy> {
    held.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .filter(|held| {
            held.target == target
                && held.generation == generation
                && (held.consumption || !consumption)
        })
}

/// The location's one held copy file for its target, which each newer copy overwrites.
fn held_copy_path(options: &LocationServe) -> PathBuf {
    let target: String = options
        .target
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect();
    std::env::temp_dir().join(format!(
        "sqlbuild-plan-copy-{}-{target}.json",
        options.location_id
    ))
}

/// Replace the held copy file through a file of its own, so plans held at once never write the same one, and pin the new copy for the plan that read it. The file is replaced and pinned under the lock, so a pin always links the copy the lock says is held.
pub(crate) fn hold_copy(
    held_copies: &Mutex<Option<HeldCopy>>,
    options: &LocationServe,
    generation: i64,
    (copy, consumption): (PreviewCopy, bool),
) -> Result<PinnedCopy, ControlError> {
    let path: PathBuf = held_copy_path(options);
    let written: PathBuf = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        uuid::Uuid::now_v7()
    ));
    let version: String = copy.version.clone();
    std::fs::write(
        &written,
        serde_json::to_vec(&copy).map_err(std::io::Error::other)?,
    )?;
    let held = HeldCopy {
        target: options.target.clone(),
        generation,
        version,
        consumption,
        path,
    };
    let mut current = held_copies.lock().unwrap_or_else(PoisonError::into_inner);
    std::fs::rename(&written, &held.path)?;
    let previous: Option<HeldCopy> = current.replace(held.clone());
    let pinned: std::io::Result<PinnedCopy> = pinned(&held);
    drop(current);
    if let Some(previous) = previous.filter(|previous| previous.path != held.path) {
        drop(std::fs::remove_file(previous.path));
    }
    Ok(pinned?)
}

/// The held copy pinned for a plan while it is still `known`, the copy the server said is unchanged; `None` once another copy replaced it.
pub(crate) fn pin_held(
    held_copies: &Mutex<Option<HeldCopy>>,
    known: &HeldCopy,
) -> Result<Option<PinnedCopy>, ControlError> {
    let current = held_copies.lock().unwrap_or_else(PoisonError::into_inner);
    match current.as_ref() {
        Some(held)
            if held.target == known.target
                && held.generation == known.generation
                && held.version == known.version
                && (held.consumption || !known.consumption) =>
        {
            Ok(Some(pinned(held)?))
        }
        _ => Ok(None),
    }
}

/// A link of the plan's own to `held`'s file, which a newer copy replacing the held file leaves as it was; a copy of the file where the file system has no hard links.
fn pinned(held: &HeldCopy) -> std::io::Result<PinnedCopy> {
    let path: PathBuf = held.path.with_extension(format!(
        "{}.{}.pin",
        std::process::id(),
        uuid::Uuid::now_v7()
    ));
    std::fs::hard_link(&held.path, &path)
        .or_else(|_| std::fs::copy(&held.path, &path).map(drop))?;
    Ok(PinnedCopy {
        version: held.version.clone(),
        consumption: held.consumption,
        path,
    })
}
