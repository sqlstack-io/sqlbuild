//! Resolve terminal dimensions and screen preferences for the host.
use crate::native_commands::_helpers::command::argv_host::python_int;
use crate::native_commands::constants::{
    CI_VARIABLE, COLUMNS_VARIABLE, DUMB_TERMINAL, FALLBACK_COLUMNS, NO_COLOR_VARIABLE,
    NO_PROGRESS_VARIABLE, TERM_VARIABLE,
};
use crate::native_commands::errors::PythonNeeded;
use std::io::{self, IsTerminal};
/// `int(os.environ["COLUMNS"])`, `0` when unset or not an integer; beyond 64 bits is Python's.
fn columns_variable() -> Result<i64, PythonNeeded> {
    let Ok(text) = std::env::var(COLUMNS_VARIABLE) else {
        return Ok(0);
    };
    let Some(number) = python_int(&text) else {
        return Ok(0);
    };
    number.parse::<i64>().map_err(|_| PythonNeeded::Arguments)
}

/// The width of the terminal on stdout, or the fallback when stdout is not one.
#[cfg(unix)]
fn stdout_columns() -> Result<i64, PythonNeeded> {
    match rustix::termios::tcgetwinsize(io::stdout()) {
        Ok(size) if size.ws_col > 0 => Ok(i64::from(size.ws_col)),
        _ => Ok(FALLBACK_COLUMNS),
    }
}

/// A console's width needs the console API; only a redirected stdout has a known width.
#[cfg(not(unix))]
fn stdout_columns() -> Result<i64, PythonNeeded> {
    if io::stdout().is_terminal() {
        return Err(PythonNeeded::Arguments);
    }
    Ok(FALLBACK_COLUMNS)
}

/// `shutil.get_terminal_size().columns`, unless only Python can tell.
pub(crate) fn terminal_columns() -> Result<i64, PythonNeeded> {
    let columns: i64 = columns_variable()?;
    if columns > 0 {
        return Ok(columns);
    }
    stdout_columns()
}

/// `stdout_supports_color`: stdout is a terminal and `NO_COLOR` is unset.
pub(crate) fn stdout_supports_color() -> bool {
    std::env::var_os(NO_COLOR_VARIABLE).is_none() && io::stdout().is_terminal()
}

/// Whether the `sqb dev` screen redraws in place: on Unix, unless `--plain` asks for appended lines, stdout or stderr is not a terminal, `TERM=dumb`, or `CI` or `SQLBUILD_NO_PROGRESS` is set.
pub(crate) fn live_screen(plain: bool) -> bool {
    cfg!(unix)
        && !plain
        && io::stdout().is_terminal()
        && io::stderr().is_terminal()
        && std::env::var(TERM_VARIABLE).as_deref() != Ok(DUMB_TERMINAL)
        && [CI_VARIABLE, NO_PROGRESS_VARIABLE]
            .iter()
            .all(|variable| std::env::var_os(variable).is_none())
}

/// Whether a live `sqb dev` screen is coloured: `NO_COLOR` turns colour off and nothing else.
pub(crate) fn screen_colour(live: bool) -> bool {
    live && std::env::var_os(NO_COLOR_VARIABLE).is_none()
}
