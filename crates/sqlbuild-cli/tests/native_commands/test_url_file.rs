//! A server whose control database URL file can't be used refuses to start, naming why and never the URL.

use std::time::Duration;

use crate::helpers::isolated_binary;
use crate::test_types::UrlFileRefusalTestCase;

#[test]
fn given_a_control_url_file_that_cannot_be_used_when_the_server_starts_then_it_refuses_naming_why_and_never_the_url()
 {
    let test_cases = [
        UrlFileRefusalTestCase {
            description: "both the URL and the URL file are set",
            url: Some("postgresql://orders:secret-in-variable@127.0.0.1:9/orders"),
            written: "postgresql://orders:secret-in-file@127.0.0.1:9/orders\n",
            named: "control-database-url",
            expected_message: "both SQLBUILD_CONTROL_DATABASE_URL and SQLBUILD_CONTROL_DATABASE_URL_FILE are set; set only one of them",
        },
        UrlFileRefusalTestCase {
            description: "the file doesn't exist",
            url: None,
            written: "postgresql://orders:secret-in-file@127.0.0.1:9/orders\n",
            named: "missing-control-database-url",
            expected_message: "couldn't read the control database URL from ",
        },
        UrlFileRefusalTestCase {
            description: "the file holds only a newline",
            url: None,
            written: "\n",
            named: "control-database-url",
            expected_message: "is empty",
        },
    ];
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");
    for test_case in test_cases {
        let directory = tempfile::tempdir().expect("isolated CLI directory");
        let binary = isolated_binary(directory.path());
        std::fs::write(
            directory.path().join("control-database-url"),
            test_case.written,
        )
        .expect("write the URL file");
        let mut server = tokio::process::Command::new(&binary);
        server
            .args(["server", "--port", "0", "--no-scheduler"])
            .current_dir(directory.path())
            .env("PATH", "")
            .env_remove("SQLBUILD_CONTROL_DATABASE_URL")
            .envs(
                test_case
                    .url
                    .map(|url| ("SQLBUILD_CONTROL_DATABASE_URL", url)),
            )
            .env(
                "SQLBUILD_CONTROL_DATABASE_URL_FILE",
                directory.path().join(test_case.named),
            )
            .kill_on_drop(true);

        let output = runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(20), server.output()).await
        });
        let (refused, stderr) = output.map_or((false, String::new()), |output| {
            let output = output.expect("server output");
            (
                !output.status.success(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
            )
        });

        assert_eq!(
            (
                refused,
                stderr.contains(test_case.expected_message),
                stderr.contains("secret"),
            ),
            (true, true, false),
            "{}: {stderr}",
            test_case.description
        );
    }
}
