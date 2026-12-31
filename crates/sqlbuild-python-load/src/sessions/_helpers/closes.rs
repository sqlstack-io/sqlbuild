//! Load sessions closed on threads of their own, which a load joins before it returns.

use std::io::Write;
use std::sync::PoisonError;
use std::thread::JoinHandle;
use std::time::Instant;

use pyo3::prelude::{Py, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyDict;
use sqlbuild_core::cli_text::main::format_phase_line::format_phase_line;
use sqlbuild_core::cli_text::models::CliStyle;
use sqlbuild_python_base::boundary::main::imported::imported;
use sqlbuild_python_base::build_progress::main::transient_lines::shared_transient_line_coordinator::shared_transient_line_coordinator;

use crate::sessions::constants::{
    CLOSE, CLOSE_POLL, CLOSE_THREAD, CLOSED_LABEL, CLOSING_MESSAGE, SLOW_CLOSE,
};
use crate::sessions::models::SessionCloses;

/// Close `session` on a thread of its own, kept in `closes`, since it may be dropped on one of the load's runtime threads, which never block on Python; the load joins the thread before it returns.
pub(crate) fn close_on_own_thread(session: Py<PyAny>, closes: &SessionCloses) {
    let closing = std::thread::Builder::new()
        .name(CLOSE_THREAD.to_owned())
        .spawn(move || {
            Python::attach(|py| {
                let _closed = session.bind(py).call_method0(CLOSE);
            });
        });
    if let Ok(closing) = closing {
        closes
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(closing);
    }
}

/// Wait for every close in `closes`, so none is still calling into Python once the command returns and the interpreter finalizes, saying so on stderr while a slow one holds the command; the caller must not hold the GIL.
pub(crate) fn join_closes(closes: &SessionCloses) {
    let started: Vec<JoinHandle<()>> =
        std::mem::take(&mut *closes.0.lock().unwrap_or_else(PoisonError::into_inner));
    let waiting = Instant::now();
    while started.iter().any(|closing| !closing.is_finished()) && waiting.elapsed() < SLOW_CLOSE {
        std::thread::sleep(CLOSE_POLL);
    }
    let slow: bool = started.iter().any(|closing| !closing.is_finished());
    if slow {
        notice(CLOSING_MESSAGE);
    }
    for closing in started {
        let _closed = closing.join();
    }
    if slow {
        let elapsed = format!("({:.2}s)", waiting.elapsed().as_secs_f64());
        let plain = CliStyle { use_color: false };
        notice(&format_phase_line(plain, true, (CLOSED_LABEL, &elapsed)));
    }
}

/// `line` on stderr through the terminal's shared line coordinator, so a live spinner is cleared and redrawn around it; written directly when Python cannot take it.
fn notice(line: &str) {
    let text = format!("{line}\n");
    let written: PyResult<()> = Python::attach(|py| {
        let keywords = PyDict::new(py);
        keywords.set_item("stream", imported(py, "sys", "stderr")?)?;
        keywords.set_item("text", &text)?;
        shared_transient_line_coordinator(py)?.call_method(
            "write_persistent",
            (),
            Some(&keywords),
        )?;
        Ok(())
    });
    if written.is_err() {
        let _ = std::io::stderr().write_all(text.as_bytes());
    }
}
