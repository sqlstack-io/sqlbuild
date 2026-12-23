//! Read `sqb dev`'s configuration and start its roles step by step, each stoppable,.

use std::net::SocketAddr;
use std::path::PathBuf;

use dagnet_commands::screen_text::models::{Problem, ProblemLevel};
use dagnet_server::api::models::DevelopmentScope;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedSender;

use crate::dev_stop::main::stop_switch::stop_switch;
use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::dev_screen::models::{DevStep, ScreenMessage};
use dagnet_commands::dev_screen::types::DevScreenParts;

use crate::native_commands::_helpers::location::execution::{
    announced_store, run_development_roles,
};
use dagnet_cli::dev_stop::models::DevEnd;
use dagnet_commands::argv::models::Namespace;
use dagnet_commands::dev_exposure::main::allowed_hosts::allowed_hosts;
use dagnet_commands::dev_exposure::main::development_address::development_address;

/// Open the store and the port, each a step that can fail, then run every role; a stop before then ends it cleanly.
pub(crate) async fn start_roles(
    namespace: &Namespace,
    (project, target): (PathBuf, String),
    (messages, actions, keys): DevScreenParts,
) -> DevEnd {
    let opened = tokio::select! {
        opened = open_services(namespace, (&project, &target), &messages) => opened,
        reason = stop_switch().requested() => return DevEnd::Stopped(reason),
    };
    let ((store, scope), listener, executable) = match opened {
        Ok(opened) => opened,
        Err(end) => return end,
    };
    match run_development_roles(
        (store, scope),
        (project, executable),
        listener,
        (
            !flag(namespace, "control_no_scheduler"),
            (messages.clone(), actions, keys),
        ),
    )
    .await
    {
        Ok(end) => end,
        Err(error) => DevEnd::NotStarted {
            reason: message(error),
            explained: false,
            next: Vec::new(),
        },
    }
}

/// The announced store, the bound port and the `sqb` executable, or how starting them failed.
async fn open_services(
    namespace: &Namespace,
    (project, target): (&PathBuf, &String),
    messages: &UnboundedSender<ScreenMessage>,
) -> Result<((ControlStore, DevelopmentScope), TcpListener, PathBuf), DevEnd> {
    let not_started = |step: DevStep, title: &str, (why, fix): (String, &str)| {
        drop(messages.send(ScreenMessage::Failed {
            step,
            detail: "failed".to_owned(),
            problem: Problem {
                level: ProblemLevel::Error,
                title: title.to_owned(),
                code: String::new(),
                at: Vec::new(),
                why: why.clone(),
                fix: fix.to_owned(),
            },
        }));
        DevEnd::NotStarted {
            reason: format!("could not {title_verb}", title_verb = verb(step)),
            explained: true,
            next: Vec::new(),
        }
    };
    let checked: Result<SocketAddr, ControlError> =
        allowed_hosts(namespace).and_then(|_| development_address(namespace));
    let address: SocketAddr = match checked {
        Ok(address) => address,
        Err(error) => {
            return Err(not_started(
                DevStep::Api,
                "UI server address",
                (message(error), "check --host, --port and --allow-host"),
            ));
        }
    };
    let executable: PathBuf = match std::env::current_exe() {
        Ok(executable) => executable,
        Err(error) => {
            return Err(DevEnd::NotStarted {
                reason: format!("could not find the sqb executable: {error}"),
                explained: false,
                next: Vec::new(),
            });
        }
    };
    let (store, scope) = match announced_store(namespace, (project, target), messages).await {
        Ok(opened) => opened,
        Err(error) => {
            return Err(not_started(
                DevStep::ControlStore,
                "control store",
                (
                    message(error),
                    "check --control-store-url, or remove .sqlbuild/control.sqlite3 if it is damaged",
                ),
            ));
        }
    };
    let listener = match tokio::net::TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            return Err(not_started(
                DevStep::Api,
                "UI server",
                (
                    format!("could not listen on {address}: {error}"),
                    "stop whatever uses the port, or pick another with --port (0 picks a free one); a --host must be an address of this machine",
                ),
            ));
        }
    };
    Ok(((store, scope), listener, executable))
}

/// What a failed step could not do, for the result line.
fn verb(step: DevStep) -> &'static str {
    match step {
        DevStep::ControlStore => "open the control store",
        DevStep::Api => "start the UI server",
        _ => "start",
    }
}

/// A control error's own words, without the category prefix.
fn message(error: ControlError) -> String {
    match error {
        ControlError::Invalid(message) => message,
        error => error.to_string(),
    }
}
