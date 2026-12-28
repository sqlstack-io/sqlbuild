//! Whether a command that reads the project may sign in to its server over plain HTTP, decided as DagNet's sign-in commands decide it.

use std::path::Path;

use dagnet_commands::argv::main::flag::flag;
use dagnet_commands::argv::models::{Namespace, Value};
use dagnet_commands::person_login::main::resolve_control::resolve_control;

/// The target's `[targets.<name>.control] allow_http_login` when `project_dir` is in a project, `false` outside one; `command` names what reads the server.
pub(crate) fn project_http_consent(
    command: &str,
    project_dir: &Path,
    (server, location, target): (&str, &str, &str),
) -> Result<bool, std::io::Error> {
    let text = |value: &str| Value::Str(value.to_owned());
    let args = Namespace {
        entries: vec![
            ("command".to_owned(), text(command)),
            (
                "project_dir".to_owned(),
                text(&project_dir.to_string_lossy()),
            ),
            ("login_server".to_owned(), text(server)),
            ("person_location".to_owned(), text(location)),
            ("target".to_owned(), text(target)),
        ],
        unrecognized: None,
    };
    let resolved = resolve_control(crate::person_login::constants::LOGIN_HOST, args)?;
    Ok(flag(&resolved, "allow_http_login"))
}
