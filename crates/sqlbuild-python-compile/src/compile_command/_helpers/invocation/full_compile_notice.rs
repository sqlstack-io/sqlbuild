//! The line that says why a compile command runs in full, and the reason its JSON records.

use crate::compile_command::_helpers::invocation::reuse_attempt::print_stderr;
use crate::compile_delta::models::ElsewhereDiagnostics;
use crate::compile_outputs::models::NativeReuseAttempt;
use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_cache::project_reuse::models::DeltaCandidate;
use sqlbuild_core::full_compile::constants::{
    DELTA_OFF, DIAGNOSTICS_ELSEWHERE_CHANGED, DIAGNOSTICS_ELSEWHERE_UNCONFIRMED, NO_PROJECT_IMAGE,
};
use sqlbuild_core::full_compile::main::full_compile_line::full_compile_line;
use sqlbuild_core::full_compile::models::FullCompile;
use sqlbuild_python_base::compile_context::main::delta::capture::capture;
use sqlbuild_python_base::compile_context::main::delta::capturing::capturing;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// What only the full compile can decide about its reason.
pub(crate) enum Undecided {
    /// The delta and the stored compile saw different diagnostics in files the edit leaves alone.
    Elsewhere(ElsewhereDiagnostics),
    /// The previous compile kept no project image: delta compiles may be off in the project's settings.
    NoImage,
}

struct Notice {
    full: FullCompile,
    edited: Vec<String>,
    undecided: Option<Undecided>,
}

static NOTICE: Mutex<Option<Notice>> = Mutex::new(None);

fn locked<T>(slot: &Mutex<T>) -> MutexGuard<'_, T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

fn print_line(py: Python<'_>, notice: &Notice) -> PyResult<()> {
    let line: String = full_compile_line(&notice.full, &notice.edited);
    print_stderr(py, &line.into_bound_py_any(py)?)
}

/// Say now why this compile runs in full, naming the `edited` files if the reason is unexpected.
pub(crate) fn announce(py: Python<'_>, full: FullCompile, edited: Vec<String>) -> PyResult<()> {
    let notice: Notice = Notice {
        full,
        edited,
        undecided: None,
    };
    print_line(py, &notice)?;
    *locked(&NOTICE) = Some(notice);
    Ok(())
}

/// Hold the reason until the full compile decides it; `settle` prints it then.
pub(crate) fn defer(undecided: Undecided, edited: Vec<String>) {
    let full: FullCompile = match undecided {
        Undecided::Elsewhere(_) => DIAGNOSTICS_ELSEWHERE_CHANGED.into(),
        Undecided::NoImage => NO_PROJECT_IMAGE.into(),
    };
    *locked(&NOTICE) = Some(Notice {
        full,
        edited,
        undecided: Some(undecided),
    });
}

/// Decide a held reason and print its line, once the full compile has its diagnostics or, when it raised before then, with what it has: a reason about other files' diagnostics stays as first held.
pub(crate) fn settle(py: Python<'_>, finished: bool) -> PyResult<()> {
    let mut slot = locked(&NOTICE);
    let Some(notice) = slot.as_mut() else {
        return Ok(());
    };
    let Some(undecided) = notice.undecided.take() else {
        return Ok(());
    };
    match undecided {
        Undecided::NoImage if !capturing() => notice.full = DELTA_OFF.into(),
        Undecided::NoImage => {}
        Undecided::Elsewhere(_) if !finished => {}
        Undecided::Elsewhere(seen) => {
            let mut reported: HashSet<String> = HashSet::new();
            capture(|capture| {
                reported.extend(
                    capture
                        .diagnostics
                        .iter()
                        .map(|diagnostic| diagnostic.json.clone()),
                );
            });
            let confirmed: bool = seen.delta.iter().all(|json| reported.contains(json))
                && !seen.stored.iter().any(|json| reported.contains(json));
            if !confirmed {
                notice.full = DIAGNOSTICS_ELSEWHERE_UNCONFIRMED.into();
            }
        }
    }
    print_line(py, notice)
}

/// The name the compile JSON records for this compile's reason, if it runs in full for one.
pub(crate) fn recorded_reason() -> Option<&'static str> {
    locked(&NOTICE)
        .as_ref()
        .map(|notice| notice.full.reason.name)
}

/// Forget the reason once the compile command is done.
pub(crate) fn clear() {
    *locked(&NOTICE) = None;
}

/// The project files the reuse check found changed, added or removed, in that order.
pub(crate) fn edited_files(attempt: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let native: Bound<'_, PyAny> = native_field(attempt, "native")?;
    let Ok(native) = native.cast::<NativeReuseAttempt>() else {
        return Ok(Vec::new());
    };
    native.get().with_attempt(|attempt| match &attempt.delta {
        DeltaCandidate::Files(changes) => changes
            .changed
            .iter()
            .chain(&changes.added)
            .chain(&changes.removed)
            .cloned()
            .collect(),
        DeltaCandidate::Unavailable(_) => Vec::new(),
    })
}
