use crate::dev_session::types::DevSetup;
use std::path::PathBuf;
use std::time::Instant;

use crate::screen_text::models::{Problem, ProblemLevel, ResultLine};

use crate::argv::main::flag::flag;
use crate::argv::main::text::text;
use crate::dev_screen::main::start_dev_screen::start_dev_screen;
use crate::dev_screen::models::{DevScreenHandle, DevStep, ScreenEnd, ScreenMessage};
use crate::dev_screen::types::DevScreenParts;
use crate::dev_session::constants::{RUN_FAILURE_STATUS, START_FAILURE_STATUS};

use crate::terminal::main::write_output::write_output;

use crate::argv::models::{Namespace, Stream};
use dagnet_cli::dev_stop::main::watch_signals::watch_signals;
use dagnet_cli::dev_stop::models::{DevEnd, StopReason, StopSwitch};

pub(crate) async fn run_dev<F: Future<Output = DevEnd>>(
    namespace: &Namespace,
    (program, stop): (&str, &'static StopSwitch),
    (development_config, screen_setup): DevSetup,
    start_roles: impl FnOnce((PathBuf, String), DevScreenParts) -> F,
) -> i32 {
    let started: Instant = Instant::now();
    let project: PathBuf =
        match std::fs::canonicalize(text(namespace, "project_dir").unwrap_or_else(|| ".".into())) {
            Ok(project) => project,
            Err(error) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!("\u{2717} {program} dev did not start  project directory: {error}\n"),
                )]));
                return START_FAILURE_STATUS;
            }
        };
    if let Err(error) = watch_signals(stop) {
        drop(write_output(&[(
            Stream::Stderr,
            &format!("\u{2717} {program} dev did not start  signals: {error}\n"),
        )]));
        return START_FAILURE_STATUS;
    }
    let root = project.clone();
    let selected = text(namespace, "target");
    let config = load_config((program, stop), move || development_config(&root, selected)).await;
    let (target, adapter): (String, String) = match &config {
        Ok(Ok(found)) => found.clone(),
        Ok(Err(_)) | Err(_) => (String::new(), String::new()),
    };
    let DevScreenHandle {
        messages,
        actions,
        keys,
        finish,
        task,
    } = start_dev_screen(
        screen_setup(
            &project,
            (&target, &adapter),
            flag(namespace, "development_plain"),
        ),
        stop,
    );
    let end: DevEnd = match config {
        Err(reason) => DevEnd::Stopped(reason),
        Ok(Err(problem)) => {
            let file: String = problem.title.clone();
            drop(messages.send(ScreenMessage::Failed {
                step: DevStep::Config,
                detail: "1 error".to_owned(),
                problem: *problem,
            }));
            DevEnd::NotStarted {
                reason: format!("configuration error in {file}"),
                explained: true,
                next: vec![(
                    format!("{program} debug"),
                    "check the configuration on its own".to_owned(),
                )],
            }
        }
        Ok(Ok(_)) => start_roles((project, target), (messages.clone(), actions, keys)).await,
    };
    finish_session((program, stop), &end, started, (finish, task)).await
}
/// The exit status and result line for how the session ended; a stop before the services were ready says so.
fn result_line(
    (program, stop): (&str, &StopSwitch),
    end: &DevEnd,
    started: Instant,
) -> (i32, ResultLine) {
    match end {
        DevEnd::Stopped(reason) => (
            reason.status(),
            ResultLine {
                failed: false,
                title: format!(
                    "{program} dev stopped{}{}",
                    reason.note(),
                    if stop.is_ready() {
                        ""
                    } else {
                        " before it was ready"
                    }
                ),
                detail: format!("ran {}", ran(started)),
                elapsed: stop.stopping_for(),
                next: Vec::new(),
            },
        ),
        DevEnd::NotStarted { reason, next, .. } => (
            START_FAILURE_STATUS,
            ResultLine {
                failed: true,
                title: format!("{program} dev did not start"),
                detail: reason.clone(),
                elapsed: Some(started.elapsed()),
                next: next.clone(),
            },
        ),
        DevEnd::Failed { reason } => (
            RUN_FAILURE_STATUS,
            ResultLine {
                failed: true,
                title: format!("{program} dev stopped"),
                detail: reason.clone(),
                elapsed: None,
                next: Vec::new(),
            },
        ),
    }
}

/// How long the session ran, as `42m 10s`.
fn ran(started: Instant) -> String {
    let seconds: u64 = started.elapsed().as_secs();
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, (seconds % 3600) / 60),
    }
}

/// The session has ended cleanly: no forced stop follows. Leave its result line, with the newest log lines when the screen did not explain a failure, and put the terminal back; its exit status.
async fn finish_session(
    (program, stop): (&str, &StopSwitch),
    end: &DevEnd,
    started: Instant,
    (finish, task): (
        tokio::sync::oneshot::Sender<ScreenEnd>,
        tokio::task::JoinHandle<()>,
    ),
) -> i32 {
    stop.disarm();
    let (status, result): (i32, ResultLine) = result_line((program, stop), end, started);
    let show_log: bool = matches!(
        end,
        DevEnd::NotStarted {
            explained: false,
            ..
        }
    ) || matches!(end, DevEnd::Failed { .. });
    drop(finish.send(ScreenEnd { result, show_log }));
    drop(task.await);
    stop.kill_all();
    stop.restore_terminal();
    status
}

/// The development target and adapter, read off the runtime's threads so a stop meanwhile is seen at once.
async fn load_config(
    (program, stop): (&str, &StopSwitch),
    load: impl FnOnce() -> Result<(String, String), Box<Problem>> + Send + 'static,
) -> Result<Result<(String, String), Box<Problem>>, StopReason> {
    let loading = tokio::task::spawn_blocking(load);
    tokio::select! {
        loaded = loading => Ok(loaded.unwrap_or_else(|error| Err(Box::new(Problem {
            level: ProblemLevel::Error,
            title: format!("{program} dev configuration"),
            code: String::new(),
            at: Vec::new(),
            why: error.to_string(),
            fix: String::new(),
        })))),
        reason = stop.requested() => Err(reason),
    }
}
