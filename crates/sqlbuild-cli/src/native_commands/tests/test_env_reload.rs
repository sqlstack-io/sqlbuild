use std::ffi::OsString;

use sqlbuild_core::process_environment::main::environment_var_os::environment_var_os;

use crate::native_commands::_helpers::location::compiler_restart::restarted_for_changes;
use crate::native_commands::_helpers::location::env_reload::reload_env_file;
use crate::native_commands::tests::helpers::{location_options, silent_compiler};
use crate::native_commands::tests::test_types::{CompilerRestartTestCase, FreshProcessTestCase};

/// Names the project directory for the test that runs in a fresh process.
const PROJECT_VARIABLE: &str = "SQB_T13_PROJECT";
/// A variable the fresh process inherits, which the env file sets at first.
const INHERITED_VARIABLE: &str = "SQB_T13_INHERITED";

#[test]
#[ignore = "runs only in the fresh process the compiler restart test starts"]
fn given_an_env_file_change_in_a_fresh_process_when_compiling_then_the_interpreter_restarts_once() {
    let test_cases = [
        CompilerRestartTestCase {
            description: "a rotated value another reload installed first still restarts the compiler",
            file: "SQB_T13_KEY=v2\nSQB_T13_INHERITED=from-file\n",
            reloads_first: 1,
            expected_restarted: true,
            expected_inherited: (INHERITED_VARIABLE, "from-file"),
        },
        CompilerRestartTestCase {
            description: "an inherited key dropped from the file restarts it with the inherited value",
            file: "SQB_T13_KEY=v2\n",
            reloads_first: 0,
            expected_restarted: true,
            expected_inherited: (INHERITED_VARIABLE, "inherited"),
        },
        CompilerRestartTestCase {
            description: "an unchanged file keeps the compiler",
            file: "SQB_T13_KEY=v2\n",
            reloads_first: 1,
            expected_restarted: false,
            expected_inherited: (INHERITED_VARIABLE, "inherited"),
        },
    ];
    let project = std::path::PathBuf::from(
        std::env::var_os(PROJECT_VARIABLE).expect("the starting test names the project"),
    );
    let options = location_options(&project);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    reload_env_file(&options);
    for test_case in test_cases {
        let restarted: bool = runtime.block_on(async {
            let compiler = silent_compiler();
            std::fs::write(project.join(".env"), test_case.file).expect("env file");
            for _ in 0..test_case.reloads_first {
                reload_env_file(&options);
            }
            restarted_for_changes(&options, Some(compiler), &[])
                .await
                .expect("no control error")
                .is_none()
        });

        assert_eq!(
            restarted, test_case.expected_restarted,
            "{}",
            test_case.description
        );
        let (name, value) = test_case.expected_inherited;
        assert_eq!(
            environment_var_os(name),
            Some(OsString::from(value)),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_an_env_file_change_when_compiling_then_the_interpreter_restarts_once() {
    let test_cases = [FreshProcessTestCase {
        description: "the compiler restarts whenever its environment is stale, whichever reload saw the change",
        fresh_process_test: "native_commands::tests::env_reload::given_an_env_file_change_in_a_fresh_process_when_compiling_then_the_interpreter_restarts_once",
        expected_summary: "1 passed",
    }];
    for test_case in test_cases {
        let directory = tempfile::tempdir().expect("temporary directory");
        std::fs::write(
            directory.path().join("sqlbuild_project.toml"),
            "name = \"shop\"\nadapter = \"duckdb\"\n",
        )
        .expect("project file");
        std::fs::write(
            directory.path().join(".env"),
            "SQB_T13_KEY=v1\nSQB_T13_INHERITED=from-file\n",
        )
        .expect("env file");

        let output = std::process::Command::new(std::env::current_exe().expect("test program"))
            .args([
                test_case.fresh_process_test,
                "--exact",
                "--ignored",
                "--test-threads=1",
            ])
            .env(PROJECT_VARIABLE, directory.path())
            .env(INHERITED_VARIABLE, "inherited")
            .output()
            .expect("fresh test process");

        let printed = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.status.success() && printed.contains(test_case.expected_summary),
            "{}: {printed}",
            test_case.description
        );
    }
}
