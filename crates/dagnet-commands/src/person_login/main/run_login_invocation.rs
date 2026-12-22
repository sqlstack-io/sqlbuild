//! Login resolves its native command options without project discovery or invocation capture.

use crate::argv::main::flag::flag;
use crate::argv::main::text::text;

use crate::terminal::main::finish_lost_stdout::finish_lost_stdout;
use crate::terminal::main::write_output::write_output;

use crate::argv::models::{Namespace, Stream};
use crate::person_login::_helpers::session::run_login::run_login;
use crate::person_login::models::{LoginAction, LoginHost, LoginOptions};

pub fn run_login_invocation(host: LoginHost, namespace: &Namespace) -> Option<i32> {
    let command = text(namespace, "command")?;
    let action = match command.as_str() {
        "logout" => LoginAction::Logout,
        "login" if text(namespace, "login_action").as_deref() == Some("status") => {
            LoginAction::Status
        }
        "login" => LoginAction::Start,
        _ => return None,
    };
    Some(
        match run_login(
            host,
            LoginOptions {
                action,
                server: text(namespace, "login_server").unwrap_or_default(),
                ca: text(namespace, "login_ca").map(Into::into),
                no_browser: flag(namespace, "login_no_browser"),
            },
            |message| {
                drop(write_output(&[(Stream::Stderr, message)]));
            },
        ) {
            Ok(Some(identity)) => match serde_json::to_string(&identity) {
                Ok(identity) => {
                    let lost = write_output(&[(Stream::Stdout, &format!("{identity}\n"))]);
                    finish_lost_stdout(lost.as_ref(), 0)
                }
                Err(_) => 1,
            },
            Ok(None) => 0,
            Err(error) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!("{} CLI {command} failed: {error}\n", host.product),
                )]));
                1
            }
        },
    )
}
