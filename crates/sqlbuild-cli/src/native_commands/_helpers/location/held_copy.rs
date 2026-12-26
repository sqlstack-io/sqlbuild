//! The plan copy a location holds: one file per target in each serving process, replaced by each newer copy it reads, pinned by each plan that reads it, and removed when the process stops.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::warehouse_metadata::models::PreviewCopy;

use crate::native_commands::constants::SHARED_COPY_EXTENSION;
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

/// The start of every copy file of the location's target; a `.` follows it, which a target's name never holds.
fn copy_file_prefix(options: &LocationServe) -> String {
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
    format!("sqlbuild-plan-copy-{}-{target}", options.location_id)
}

/// This process's one held copy file for the location's target, which each newer copy overwrites. The process ID in its name, which its writes and pins keep, tells a later start whose copy a file is.
fn held_copy_path(options: &LocationServe) -> PathBuf {
    std::env::temp_dir().join(format!(
        "{}.{}.{SHARED_COPY_EXTENSION}",
        copy_file_prefix(options),
        std::process::id()
    ))
}

/// Remove the held copy file once the location stops; plans that still read it hold pins of their own.
pub(crate) fn release_copy(held_copies: &Mutex<Option<HeldCopy>>) {
    if let Some(held) = held_copies
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        drop(std::fs::remove_file(held.path));
    }
}

/// Remove the copy files of the location's target in `directory` that no live process holds: a stopped or killed process's held copy, its unfinished writes and its pins, and the one file versions without a process ID in the name shared.
pub(crate) fn remove_stale_copies(directory: &Path, options: &LocationServe) {
    let prefix: String = copy_file_prefix(options);
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let stale: bool = name
            .to_str()
            .and_then(|name| name.strip_prefix(&prefix))
            .and_then(|rest| rest.strip_prefix('.'))
            .is_some_and(|rest| {
                rest == SHARED_COPY_EXTENSION
                    || rest.split_once('.').is_some_and(|(owner, _)| {
                        owner
                            .parse::<u32>()
                            .is_ok_and(|owner| owner != std::process::id() && !process_alive(owner))
                    })
            });
        if stale {
            drop(std::fs::remove_file(entry.path()));
        }
    }
}

/// Whether process `pid` still runs: a signal check that delivers nothing, where refusal means it exists. Elsewhere every process counts as alive, so nothing another process may hold is removed.
fn process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        match i32::try_from(pid).map(rustix::process::Pid::from_raw) {
            Ok(Some(pid)) => !matches!(
                rustix::process::test_kill_process(pid),
                Err(rustix::io::Errno::SRCH)
            ),
            Ok(None) | Err(std::num::TryFromIntError { .. }) => true,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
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
