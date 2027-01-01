//! Names the launcher shares with the Python CLI and its packaging.

pub const PUBLISH_COMMAND: &str = "publish";
/// A supervised worker consumes its pinned source before loading the project.
pub const WORKER_CHECKOUT: &str = "SQLBUILD_WORKER_CHECKOUT";
pub const FROZEN_ENTRY: &str = "import sys; sys.path.append(sys.argv.pop(1)); from sqlbuild.cli.entry.main.launched import main; sys.exit(main())";

/// The console script the `sqlbuild` wheel installs beside `sqb`; it runs the Python CLI.
#[cfg(not(windows))]
pub const PYTHON_CLI_SCRIPT: &str = "sqlbuild-python";
/// The console script the `sqlbuild` wheel installs beside `sqb`; it runs the Python CLI.
#[cfg(windows)]
pub const PYTHON_CLI_SCRIPT: &str = "sqlbuild-python.exe";
/// The first argument naming the launch record the Python CLI may write for this invocation.
pub const LAUNCH_RECORD_OPTION: &str = "--sqlbuild-launch-record=";
/// The program name argparse reports, fixed by the Python parser.
pub const PROGRAM_NAME: &str = "sqb";
pub const VERSION_OPTIONS: [&str; 2] = ["--version", "-V"];
/// The version `--version` prints, alone or among other options; the wheels share it.
pub const PROGRAM_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Global options naming the project directory, exactly as the Python parser spells them.
pub const PROJECT_DIR_OPTIONS: [&str; 2] = ["--project-dir", "--sqb-project-dir"];
/// Prefixes argparse could expand to a project directory option.
pub const PROJECT_DIR_ABBREVIATION_PREFIXES: [&str; 2] = ["--p", "--sq"];
/// Domain separator of the launch key digest; bump when its inputs change.
pub const LAUNCH_KEY_DOMAIN: &str = "sqlbuild-launch-key-1";
/// mimalloc's purge delay in milliseconds for the Python CLI, unless the user sets one.
pub const ALLOCATOR_PURGE_DELAY: (&str, &str) = ("MIMALLOC_PURGE_DELAY", "100");
/// Exit code when the Python CLI cannot be started.
pub const HANDOFF_FAILURE_EXIT_CODE: i32 = 1;
/// Commands given their server directly that resolve it, its location, target and plain-HTTP consent as DagNet's sign-in commands do before they run.
pub const SERVER_COMMANDS: [&str; 5] = ["runs", "logs", "location", "control", "login"];
