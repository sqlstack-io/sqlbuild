//! Whether the running local command took its cursor window from the past run it selects from.

use std::cell::Cell;

thread_local! {
    static INHERITED_WINDOW: Cell<bool> = const { Cell::new(false) };
}

/// Run `run` with `inherited` as whether the command's cursor window came from a past run, restoring the enclosing value after.
pub(crate) fn with_inherited_window<T>(inherited: bool, run: impl FnOnce() -> T) -> T {
    let outer: bool = INHERITED_WINDOW.replace(inherited);
    let result: T = run();
    INHERITED_WINDOW.set(outer);
    result
}

/// Whether the running command's cursor window came from a past run.
pub(crate) fn window_inherited() -> bool {
    INHERITED_WINDOW.get()
}
