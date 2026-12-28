//! Person commands read and ask through the control server's HTTPS API, never privileged database access: `sqb control`, `sqb runs` and `sqb logs`.

use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::argv::main::text::text;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::main::_run_warehouse_sync::run_warehouse_sync;
use crate::person_login::main::read_node_sql::read_node_sql;
use dagnet_commands::argv::models::{Namespace, Stream};
use dagnet_commands::person_login::main::run_reads_invocation::run_reads_invocation;

pub(crate) fn run_person_invocation(namespace: &Namespace) -> Option<i32> {
    if let Some(code) = run_reads_invocation::<crate::person_login::models::RunViews>(
        (
            crate::person_login::constants::LOGIN_HOST,
            sqlbuild_orchestration::releases::main::client_release::client_release(),
        ),
        namespace,
    ) {
        return Some(code);
    }
    if text(namespace, "command").as_deref() != Some("control") {
        return None;
    }
    let action = text(namespace, "person_action");
    let misuse = match (action.as_deref(), text(namespace, "person_node").is_some()) {
        (Some("sync"), true) => Some("sync takes no node; it syncs the whole target"),
        (Some("sql"), false) => Some("sql needs an exact node key, for example model:orders"),
        _ => None,
    };
    if let Some(message) = misuse {
        drop(write_output(&[(
            Stream::Stderr,
            &format!("sqb control: error: {message}\n"),
        )]));
        return Some(2);
    }
    if action.as_deref() == Some("sync") {
        return Some(run_warehouse_sync(namespace));
    }
    drop(write_output(&[(
        Stream::Stderr,
        "Reading published SQL…\n",
    )]));
    let result = (|| {
        let location = text(namespace, "person_location")
            .unwrap_or_default()
            .parse()
            .map_err(|_| std::io::Error::other("--location-id must be a UUID"))?;
        let ca = text(namespace, "login_ca").map(std::path::PathBuf::from);
        let sql = read_node_sql(
            (
                &text(namespace, "login_server").unwrap_or_default(),
                ca.as_deref(),
                flag(namespace, "allow_http_login"),
            ),
            (
                location,
                &text(namespace, "target").unwrap_or_default(),
                &text(namespace, "person_node").unwrap_or_default(),
            ),
        )?;
        serde_json::to_string(&sql).map_err(std::io::Error::other)
    })();
    Some(match result {
        Ok(json) => {
            let lost = write_output(&[(Stream::Stdout, &format!("{json}\n"))]);
            if lost.is_some() {
                drop(write_output(&[(
                    Stream::Stderr,
                    "SQL inspection failed: could not write JSON to stdout\n",
                )]));
                1
            } else {
                drop(write_output(&[(
                    Stream::Stderr,
                    "Published SQL read successfully\n",
                )]));
                0
            }
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("SQL inspection failed: {error}\n"),
            )]));
            1
        }
    })
}
