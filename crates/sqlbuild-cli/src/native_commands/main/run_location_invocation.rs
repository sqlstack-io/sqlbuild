//! A location supervisor stays native while each compilation uses the installed project interpreter; its health check needs no interpreter.

use std::path::Path;

use chrono::Utc;
use serde_json::json;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
use sqlbuild_orchestration::platform::models::LocationState;

use crate::native_commands::_helpers::location::health::health_exit_code;
use uuid::Uuid;

use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::argv::main::text::text;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::execution::location_options;
use crate::native_commands::main::_run_dev::run_development;
use crate::native_commands::main::_run_location::run_location;
use dagnet_commands::argv::models::{Namespace, Stream};
use dagnet_commands::location::main::run_republish::run_republish;

/// Health needs no Python CLI; serving and development return `None` without one so the caller reports it.
pub(crate) fn run_location_invocation(namespace: &Namespace, script: Option<&Path>) -> Option<i32> {
    let development = text(namespace, "command").as_deref() == Some("dev");
    let location_command = text(namespace, "location_command");
    if !development && text(namespace, "command").as_deref() != Some("location") {
        return None;
    }
    if !development && location_command.as_deref() == Some("health") {
        return Some(location_health(namespace));
    }
    if !development && location_command.as_deref() == Some("republish") {
        return Some(run_republish(
            (
                crate::person_login::constants::LOGIN_HOST,
                sqlbuild_orchestration::releases::main::client_release::client_release,
            ),
            namespace,
        ));
    }
    if !development && location_command.as_deref() != Some("serve") {
        return None;
    }
    let script = script?;
    if development {
        dagnet_process::allocator::main::limit_server_arenas::limit_server_arenas();
        return Some(run_development(namespace));
    }
    let result = (|| {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        let options = location_options(namespace)?;
        let bearer = std::env::var("SQLBUILD_LOCATION_TOKEN").map_err(|_| {
            std::io::Error::other(
                "SQLBUILD_LOCATION_TOKEN must contain a UTF-8 location credential",
            )
        })?;
        if bearer.trim().is_empty() {
            return Err(std::io::Error::other("SQLBUILD_LOCATION_TOKEN must not be blank").into());
        }
        runtime.block_on(run_location(options, script, &bearer))
    })();
    Some(match result {
        Ok(()) => {
            drop(write_output(&[(
                Stream::Stderr,
                "Code location stopped successfully\n",
            )]));
            0
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Code location failed: {error}\n"),
            )]));
            1
        }
    })
}

/// `sqb location health`: 0 when healthy, 1 when anything failed or is down, 2 when unanswered, 3 while starting.
fn location_health(namespace: &Namespace) -> i32 {
    drop(write_output(&[(
        Stream::Stderr,
        "Checking location health...\n",
    )]));
    match read_state(namespace) {
        Ok((location_id, target, state)) => {
            let document = json!({"location_id": location_id, "target": target, "state": state});
            drop(write_output(&[
                (Stream::Stdout, &format!("{document}\n")),
                (Stream::Stderr, "Location health checked successfully\n"),
            ]));
            health_exit_code(state, flag(namespace, "location_allow_starting"))
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Location health check failed: {error}\n"),
            )]));
            2
        }
    }
}

fn read_state(namespace: &Namespace) -> Result<(Uuid, String, LocationState), String> {
    let location_id: Uuid = text(namespace, "location_id")
        .unwrap_or_default()
        .parse()
        .map_err(|_| "location ID must be a UUID".to_owned())?;
    let target = text(namespace, "target").unwrap_or_default();
    if target.trim().is_empty() {
        return Err("target must not be blank".into());
    }
    let bearer = match std::env::var("SQLBUILD_LOCATION_TOKEN") {
        Ok(bearer) if !bearer.trim().is_empty() => bearer,
        _ => return Err("SQLBUILD_LOCATION_TOKEN must contain the location's credential".into()),
    };
    let server_url = text(namespace, "location_server_url").unwrap_or_default();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let observations = runtime
        .block_on(async {
            connect_location_work((&server_url, &bearer), location_id)?
                .recent_health(&target)
                .await
        })
        .map_err(|error| error.to_string())?;
    let state = LocationState::of(&observations, (&target, Utc::now()));
    Ok((location_id, target, state))
}
