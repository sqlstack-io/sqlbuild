//! Ending an interrupted process without waiting for what is left in it, and the last resort after Ctrl+C: ending it when the interrupt watcher stops making progress, as when a thread holds the interpreter and never lets it go. That last resort needs no interpreter.

use std::io::{IsTerminal, Write};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_host::entries::models::ExecutorHost;

use crate::boundary::main::imported::imported;
use crate::native_host::_helpers::terminal_settings::restore_terminal;
use crate::native_host::constants::{
    FORCED_EXIT_WAIT, INTERRUPTED_CODE, INTERRUPTED_LINE, STUCK_AFTER, STUCK_EXIT_WAIT, STUCK_LINE,
    STUCK_POLL,
};
use crate::native_host::main::host_entry::host_entry;
use crate::native_host::models::InterruptWatch;

/// Start `target` on a Python daemon thread, which interpreter exit doesn't wait for, with `keywords` when given.
fn background<'py>(
    target: Bound<'py, PyAny>,
    keywords: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = target.py();
    let options: Bound<'py, PyDict> = PyDict::new(py);
    options.set_item("target", target)?;
    options.set_item("daemon", true)?;
    if let Some(keywords) = keywords {
        options.set_item("kwargs", keywords)?;
    }
    let thread: Bound<'py, PyAny> =
        imported(py, "threading", "Thread")?.call((), Some(&options))?;
    thread.call_method0("start")?;
    Ok(thread)
}

/// Cancel every running statement without waiting for the warehouse's answer.
pub(crate) fn cancel_statements(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    background(host_entry(py, ExecutorHost::CancelRunningStatements)?, None)
}

/// Cancel the statements a first Ctrl+C found running, sparing the cleanup a handler of that press has already started.
pub(crate) fn cancel_statements_at_first_press(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let keywords: Bound<'_, PyDict> = PyDict::new(py);
    keywords.set_item("first_interrupt", true)?;
    background(
        host_entry(py, ExecutorHost::CancelRunningStatements)?,
        Some(keywords),
    )
}

/// The one line an interrupted command ends with.
pub(crate) fn announce(watch: &InterruptWatch) {
    if watch.announced.swap(true, Ordering::SeqCst) {
        return;
    }
    let mut stderr: std::io::Stderr = std::io::stderr();
    let lead: &str = if stderr.is_terminal() { "\n" } else { "" };
    drop(writeln!(stderr, "{lead}{INTERRUPTED_LINE}"));
}

/// Cancel statements, flush, restore the terminal, say so and end the process with 130.
pub(crate) fn force_exit(py: Python<'_>, watch: &InterruptWatch) -> PyResult<()> {
    let wait = |thread: PyResult<Bound<'_, PyAny>>| {
        drop(
            thread
                .and_then(|thread| thread.call_method1("join", (FORCED_EXIT_WAIT.as_secs_f64(),))),
        );
    };
    wait(cancel_statements(py));
    wait(
        imported(py, "sys", "stdout")
            .and_then(|stdout| stdout.getattr("flush"))
            .and_then(|flush| background(flush, None)),
    );
    if let Some(terminal) = &watch.terminal {
        drop(restore_terminal(py, terminal));
    }
    announce(watch);
    imported(py, "os", "_exit")?.call1((INTERRUPTED_CODE,))?;
    Ok(())
}

/// Have SIGUSR1 write every thread's Python stack to standard error while the command runs, when the platform has it and nothing else handles it; whether it does.
pub(crate) fn register_stack_dump(py: Python<'_>) -> PyResult<bool> {
    let signal = py.import("signal")?;
    let faulthandler = py.import("faulthandler")?;
    if !signal.hasattr("SIGUSR1")? || !faulthandler.hasattr("register")? {
        return Ok(false);
    }
    let number = signal.getattr("SIGUSR1")?;
    if !signal
        .call_method1("getsignal", (&number,))?
        .is(signal.getattr("SIG_DFL")?)
    {
        return Ok(false);
    }
    faulthandler.call_method1("register", (&number, 2, true, false))?;
    Ok(true)
}

/// Give SIGUSR1 back once the command ends.
pub(crate) fn unregister_stack_dump(py: Python<'_>) -> PyResult<()> {
    let number = py.import("signal")?.getattr("SIGUSR1")?;
    py.import("faulthandler")?
        .call_method1("unregister", (number,))?;
    Ok(())
}

/// Start guarding `watch`; the guard returns once the sender is dropped.
pub(crate) fn guard_stuck(
    watch: &Arc<InterruptWatch>,
) -> std::io::Result<(Sender<()>, JoinHandle<()>)> {
    let (stop, stopped): (Sender<()>, Receiver<()>) = channel();
    let watch: Arc<InterruptWatch> = Arc::clone(watch);
    let thread = std::thread::Builder::new()
        .name("sqlbuild-stuck-exit".to_owned())
        .spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(STUCK_POLL) {
                if watch
                    .stalled()
                    .is_some_and(|stalled| stalled >= STUCK_AFTER)
                {
                    end_stuck(&watch);
                }
            }
        })?;
    Ok((stop, thread))
}

/// Say the process is stuck, list its threads and their Python stacks, then exit with 130; it is killed `STUCK_EXIT_WAIT` from now if a write or C exit handler blocks on what a stuck thread holds.
fn end_stuck(watch: &InterruptWatch) -> ! {
    kill_later();
    let mut stderr: std::io::Stderr = std::io::stderr();
    drop(writeln!(
        stderr,
        "error: sqb made no progress for {} s after Ctrl+C {STUCK_LINE}",
        STUCK_AFTER.as_secs()
    ));
    write_threads(&mut stderr);
    if watch.dumps_stacks {
        write_python_stacks();
    }
    announce(watch);
    std::process::exit(i32::try_from(INTERRUPTED_CODE).unwrap_or(1))
}

/// Each thread of the process with its state and what the kernel says it waits in.
#[cfg(target_os = "linux")]
fn write_threads(out: &mut impl Write) {
    let Ok(tasks) = std::fs::read_dir("/proc/self/task") else {
        return;
    };
    for task in tasks.flatten() {
        let read = |name: &str| -> String {
            match std::fs::read_to_string(task.path().join(name)) {
                Ok(text) => text.trim().to_owned(),
                Err(error) => format!("unreadable ({error})"),
            }
        };
        let stat: String = read("stat");
        let state: &str = stat
            .rsplit_once(") ")
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .unwrap_or("?");
        drop(writeln!(
            out,
            "  thread {} {:?}: state {state}, waiting in {}",
            task.file_name().to_string_lossy(),
            read("comm"),
            read("wchan"),
        ));
    }
}

#[cfg(not(target_os = "linux"))]
fn write_threads(_out: &mut impl Write) {}

/// `faulthandler`'s dump of every thread's Python stack, which it writes from the signal handler without the interpreter's lock; `raise` returns once the handler has run.
#[cfg(unix)]
fn write_python_stacks() {
    let _ = nix::sys::signal::raise(nix::sys::signal::Signal::SIGUSR1);
}

#[cfg(not(unix))]
fn write_python_stacks() {}

/// Kill the process after `STUCK_EXIT_WAIT`, whatever its other threads hold.
#[cfg(unix)]
fn kill_later() {
    drop(std::thread::Builder::new().spawn(|| {
        std::thread::sleep(STUCK_EXIT_WAIT);
        let _ = nix::sys::signal::kill(nix::unistd::Pid::this(), nix::sys::signal::Signal::SIGKILL);
    }));
}

#[cfg(not(unix))]
fn kill_later() {}
