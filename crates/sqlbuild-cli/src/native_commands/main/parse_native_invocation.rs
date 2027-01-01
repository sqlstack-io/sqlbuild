//! Parse once with the shared command table before resolving the optional Python CLI.

use std::ffi::OsString;

use crate::argv::main::namespace_defaults::namespace_defaults;
use crate::argv::main::parse_cli_arguments::parse_cli_arguments;
use crate::native_commands::_helpers::command::argv_host::NativeArgvHost;
use crate::native_commands::_helpers::command::decision::review_json_failure;
use dagnet_commands::argv::main::text::text;

use crate::native_commands::_helpers::command::terminal::{
    stdout_supports_color, terminal_columns,
};
use dagnet_commands::terminal::main::finish_rejected_parse::finish_rejected_parse;

use crate::native_commands::constants::{FALLBACK_COLUMNS, NO_COLOR_OPTION};
use crate::native_commands::errors::PythonNeeded;
use crate::native_commands::models::NativeParse;
use dagnet_commands::argv::models::{ArgvOutcome, ArgvSettings, Namespace, Run};

fn native_arguments(arguments: &[OsString]) -> Result<Vec<String>, PythonNeeded> {
    arguments
        .iter()
        .map(|argument| argument.to_str().map(str::to_owned))
        .collect::<Option<_>>()
        .ok_or(PythonNeeded::Arguments)
}

pub(crate) fn parse_native_invocation(arguments: &[OsString]) -> Result<NativeParse, PythonNeeded> {
    let arguments = native_arguments(arguments)?;
    let use_color =
        !arguments.iter().any(|argument| argument == NO_COLOR_OPTION) && stdout_supports_color();
    let columns = terminal_columns();
    let needs_python_width = columns.is_err();
    let settings = ArgvSettings {
        columns: columns.unwrap_or(FALLBACK_COLUMNS),
        use_color,
    };
    let mut host = NativeArgvHost::default();
    let outcome: ArgvOutcome = parse_cli_arguments(
        &arguments,
        namespace_defaults(),
        Run::new(&settings, &mut host),
    );
    if needs_python_width
        && !outcome.parsed.as_ref().is_ok_and(|namespace| {
            match text(namespace, "command").as_deref() {
                Some("location-worker") => true,
                Some("location") => matches!(
                    text(namespace, "location_command").as_deref(),
                    Some("health" | "republish")
                ),
                _ => false,
            }
        })
    {
        return Err(PythonNeeded::Arguments);
    }
    if host.needs_python {
        return Err(PythonNeeded::Arguments);
    }
    let namespace: Namespace = match outcome.parsed {
        Err(_) if review_json_failure(&arguments, &outcome) => return Err(PythonNeeded::Arguments),
        Err(code) => {
            return Ok(NativeParse::Exit(finish_rejected_parse(
                &outcome.writes,
                code,
            )));
        }
        Ok(namespace) if outcome.writes.is_empty() => namespace,
        Ok(_) => return Err(PythonNeeded::Arguments),
    };
    Ok(NativeParse::Invocation {
        namespace,
        use_color,
    })
}
