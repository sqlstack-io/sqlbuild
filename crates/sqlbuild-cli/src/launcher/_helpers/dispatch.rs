//! Decide how one invocation runs: from a launch record, natively, or in the Python CLI.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use crate::launcher::_helpers::env_file::load_project_env_file;
use dagnet_cli::launcher::main::beside::beside;
use dagnet_cli::launcher::main::hand_off::hand_off;
use sqlbuild_core::process_environment::main::environment_overlay::environment_overlay;
use sqlbuild_core::process_environment::main::environment_var_os::environment_var_os;

use crate::launcher::_helpers::launch_key::{launch_key, launch_record_path};
use crate::launcher::_helpers::messages::{
    print_version, report_handoff_failure, report_missing_python_cli,
};
use crate::launcher::constants::{
    ALLOCATOR_PURGE_DELAY, HANDOFF_FAILURE_EXIT_CODE, LAUNCH_RECORD_OPTION, PYTHON_CLI_SCRIPT,
    SERVER_COMMANDS, VERSION_OPTIONS,
};
use crate::native_commands::main::parse_native_invocation::parse_native_invocation;
use crate::native_commands::main::run_control_invocation::run_control_invocation;
use crate::native_commands::main::run_location_invocation::run_location_invocation;
use crate::native_commands::main::run_native_invocation::run_native_invocation;
use crate::native_commands::main::run_person_invocation::run_person_invocation;
use crate::native_commands::main::run_sensor_invocation::run_sensor_invocation;
use crate::native_commands::models::NativeParse;
use crate::person_login::main::login_target::login_target;
use crate::replay::main::serve_reused_compile::serve_reused_compile;
use dagnet_commands::argv::main::text::text;
use dagnet_commands::argv::models::{Stream, Value};
use dagnet_commands::person_login::main::resolve_control::resolve_control;
use dagnet_commands::person_login::main::run_login_invocation::run_login_invocation;
use dagnet_commands::terminal::main::write_output::write_output;

/// The launch record path and key for these arguments, when the directory is known.
fn launch_record(
    program: &Path,
    script: &Path,
    arguments: &[OsString],
) -> Option<(PathBuf, String)> {
    let Ok(cwd) = std::env::current_dir() else {
        return None;
    };
    let key = launch_key(program, script, arguments, &cwd);
    launch_record_path(arguments, &cwd, &key).map(|path| (path, key))
}

/// The variables the Python CLI must have set or unset, from this process's environment overlay.
fn overlay_changes() -> Vec<(OsString, Option<OsString>)> {
    let overlay = environment_overlay();
    let mut changes: Vec<(OsString, Option<OsString>)> = overlay
        .remove
        .into_iter()
        .map(|name| (name, None))
        .collect();
    changes.extend(
        overlay
            .set
            .into_iter()
            .map(|(name, value)| (name, Some(value))),
    );
    changes.extend(allocator_default(environment_var_os(
        ALLOCATOR_PURGE_DELAY.0,
    )));
    changes
}

/// The allocator purge delay to set for the Python CLI, none when the user's `inherited` one stands.
pub(crate) fn allocator_default(
    inherited: Option<OsString>,
) -> Option<(OsString, Option<OsString>)> {
    let (name, value) = ALLOCATOR_PURGE_DELAY;
    inherited
        .is_none()
        .then(|| (OsString::from(name), Some(OsString::from(value))))
}

fn exit_code(code: i64) -> i32 {
    i32::try_from(code).unwrap_or(HANDOFF_FAILURE_EXIT_CODE)
}

/// Run one invocation started at `started` and return its exit code.
pub(crate) fn launch(arguments: Vec<OsString>, started: (Instant, SystemTime)) -> i32 {
    if let [only] = arguments.as_slice()
        && VERSION_OPTIONS.iter().any(|option| only == option)
    {
        print_version();
        return 0;
    }
    if let Err(code) = load_project_env_file(&arguments) {
        return code;
    }
    let mut native = parse_native_invocation(&arguments);
    if let Ok(NativeParse::Exit(code)) = &native {
        return *code;
    }
    if let Ok(NativeParse::Invocation { namespace, .. }) = &mut native
        && text(namespace, "command")
            .is_some_and(|command| SERVER_COMMANDS.contains(&command.as_str()))
    {
        match resolve_control(
            crate::person_login::constants::LOGIN_HOST,
            namespace.clone(),
        ) {
            Ok(resolved) => *namespace = resolved,
            Err(error) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!("sqb: {error}\n"),
                )]));
                return 2;
            }
        }
    }
    if let Ok(NativeParse::Invocation { namespace, .. }) = &mut native
        && matches!(
            text(namespace, "command").as_deref(),
            Some("login" | "logout")
        )
        && text(namespace, "target").is_none()
        && text(namespace, "login_server").is_some_and(|server| server.starts_with("http://"))
    {
        let project_dir: String = text(namespace, "project_dir").unwrap_or_default();
        match std::env::current_dir()
            .map_err(|error| error.to_string())
            .and_then(|directory| login_target(&directory.join(project_dir)))
        {
            Ok(Some(target)) => namespace.set("target", Value::Str(target)),
            Ok(None) => {}
            Err(error) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    &format!("sqb: {error}\n"),
                )]));
                return 2;
            }
        }
    }
    if let Ok(NativeParse::Invocation { namespace, .. }) = &native
        && let Some(code) =
            run_login_invocation(crate::person_login::constants::LOGIN_HOST, namespace)
    {
        return code;
    }
    if let Ok(NativeParse::Invocation { namespace, .. }) = &native
        && let Some(code) = run_person_invocation(namespace)
    {
        return code;
    }
    if let Ok(NativeParse::Invocation { namespace, .. }) = &native
        && let Some(code) = run_control_invocation(namespace)
    {
        return code;
    }
    let program: PathBuf = std::env::current_exe().unwrap_or_default();
    let script = beside(&program, PYTHON_CLI_SCRIPT);
    if let Ok(NativeParse::Invocation { namespace, .. }) = &native
        && let Some(code) = run_location_invocation(namespace, script.as_deref())
    {
        return code;
    }
    if let Ok(NativeParse::Invocation { namespace, .. }) = &native
        && let Some(code) = run_sensor_invocation(namespace, script.as_deref())
    {
        return code;
    }
    let Some(script) = script else {
        report_missing_python_cli(&program);
        return HANDOFF_FAILURE_EXIT_CODE;
    };
    let mut handed: Vec<OsString> = Vec::with_capacity(arguments.len() + 1);
    let record: Option<(PathBuf, String)> = launch_record(&program, &script, &arguments);
    if let Some((path, key)) = &record
        && let Some(code) = serve_reused_compile(path, key, started)
    {
        return exit_code(code);
    }
    if let Ok(NativeParse::Invocation {
        namespace,
        use_color,
    }) = native
        && let Ok(code) = run_native_invocation(&namespace, &script, use_color)
    {
        return code;
    }
    if let Some((path, _)) = record {
        let mut option = OsString::from(LAUNCH_RECORD_OPTION);
        option.push(path.as_os_str());
        handed.push(option);
    }
    handed.extend(arguments);
    match hand_off(&script, &handed, &overlay_changes()) {
        Ok(Some(code)) => code,
        Ok(None) => HANDOFF_FAILURE_EXIT_CODE,
        Err(error) => {
            report_handoff_failure(&script, &error);
            HANDOFF_FAILURE_EXIT_CODE
        }
    }
}
