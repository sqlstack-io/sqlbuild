//! A location supervisor stays native while each compilation uses the installed project interpreter; its health check needs no interpreter.

use std::path::Path;

use chrono::Utc;
use dagnet_commands::location::main::location_health::location_health;
use sqlbuild_orchestration::platform::main::work::connect_location_work::connect_location_work;
use sqlbuild_orchestration::platform::models::LocationState;

use crate::native_commands::_helpers::location::health::health_exit_code;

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
        return Some(location_health(
            namespace,
            "SQLBUILD_LOCATION_TOKEN",
            |runtime, server, location_id, target| {
                let observations = runtime
                    .block_on(async {
                        connect_location_work(server, location_id)?
                            .recent_health(target)
                            .await
                    })
                    .map_err(|error| error.to_string())?;
                let state = LocationState::of(&observations, (target, Utc::now()));
                Ok(state)
            },
            health_exit_code,
        ));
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
