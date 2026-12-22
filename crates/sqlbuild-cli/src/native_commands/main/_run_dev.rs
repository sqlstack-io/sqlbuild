//! Collapse the production API, scheduler and outbound location into one local process tree.

use std::path::PathBuf;
use std::time::Instant;

use dagnet_commands::screen_text::models::Problem;

use crate::dev_stop::constants::{RUNTIME_SHUTDOWN, START_FAILURE_STATUS};
use crate::dev_stop::main::stop_switch::stop_switch;
use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::argv::main::text::text;
use dagnet_commands::dev_screen::main::start_dev_screen::start_dev_screen;
use dagnet_commands::dev_screen::models::{DevScreenHandle, DevStep, ScreenMessage};

use dagnet_commands::roles::main::scheduler_runtime::scheduler_runtime;
use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::dev_start::{
    finish_session, load_config, start_roles,
};
use crate::native_commands::_helpers::location::execution::screen_setup;
use dagnet_cli::dev_stop::main::watch_signals::watch_signals;
use dagnet_cli::dev_stop::models::{DevEnd, StopReason};
use dagnet_commands::argv::models::{Namespace, Stream};

/// Run `sqb dev` until it is stopped or fails, leave its result line, and return its exit status.
async fn run_dev(namespace: &Namespace) -> i32 {
    let started: Instant = Instant::now();
    let project: PathBuf =
        match std::fs::canonicalize(text(namespace, "project_dir").unwrap_or_else(|| ".".into())) {
            Ok(project) => project,
            Err(error) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!("\u{2717} sqb dev did not start  project directory: {error}\n"),
                )]));
                return START_FAILURE_STATUS;
            }
        };
    if let Err(error) = watch_signals(stop_switch()) {
        drop(write_output(&[(
            Stream::Stderr,
            &format!("\u{2717} sqb dev did not start  signals: {error}\n"),
        )]));
        return START_FAILURE_STATUS;
    }
    let config: Result<Result<(String, String), Box<Problem>>, StopReason> =
        load_config(&project, text(namespace, "target")).await;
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
        stop_switch(),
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
                    "sqb debug".to_owned(),
                    "check the configuration on its own".to_owned(),
                )],
            }
        }
        Ok(Ok(_)) => {
            start_roles(
                namespace,
                (project, target),
                (messages.clone(), actions, keys),
            )
            .await
        }
    };
    finish_session(&end, started, (finish, task)).await
}

/// `sqb dev`: its own result line and exit status; leftover tasks get a moment, never a hang.
pub(super) fn run_development(namespace: &Namespace) -> i32 {
    let runtime = match scheduler_runtime() {
        Ok(runtime) => runtime,
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("\u{2717} sqb dev did not start  {error}\n"),
            )]));
            return START_FAILURE_STATUS;
        }
    };
    let status: i32 = runtime.block_on(run_dev(namespace));
    runtime.shutdown_timeout(RUNTIME_SHUTDOWN);
    status
}
