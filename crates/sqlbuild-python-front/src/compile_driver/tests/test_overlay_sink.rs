use std::collections::BTreeMap;

use sqlbuild_config::command_connection::constants::LOCAL_CONFIG_FILENAME;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;

use crate::compile_driver::_helpers::model_sinks::overlay_sink;
use crate::compile_driver::models::TargetSink;
use crate::compile_driver::tests::test_types::OverlaySinkTestCase;

#[test]
fn given_a_sink_in_both_files_when_overlaying_then_the_local_file_wins() {
    let test_cases = [
        OverlaySinkTestCase {
            description: "local keys switch on a sink the project file switches off",
            project: "enabled = false\n",
            local: "connection = 'clickhouse_ci'\nloader_schema = 'default'\n",
            expected_enabled: true,
            expected_decided: LOCAL_CONFIG_FILENAME,
            expected_file: LOCAL_CONFIG_FILENAME,
            expected_connection_file: LOCAL_CONFIG_FILENAME,
        },
        OverlaySinkTestCase {
            description: "the local file switches off a sink the project file configures",
            project: "connection = 'clickhouse_dev'\nloader_schema = 'default'\n",
            local: "enabled = false\n",
            expected_enabled: false,
            expected_decided: LOCAL_CONFIG_FILENAME,
            expected_file: PROJECT_CONFIG_FILENAME,
            expected_connection_file: PROJECT_CONFIG_FILENAME,
        },
        OverlaySinkTestCase {
            description: "a project file connection stays the project file's when the local file \
                          sets only loader_schema",
            project: "connection = 'clickhouse_prod'\n",
            local: "loader_schema = 'default'\n",
            expected_enabled: true,
            expected_decided: LOCAL_CONFIG_FILENAME,
            expected_file: "sqlbuild_project.toml and sqlbuild_local.toml",
            expected_connection_file: PROJECT_CONFIG_FILENAME,
        },
        OverlaySinkTestCase {
            description: "enabled true is SQLBuild's and stays out of the SQLLoad keys",
            project: "enabled = true\nconnection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            local: "enabled = true\n",
            expected_enabled: true,
            expected_decided: LOCAL_CONFIG_FILENAME,
            expected_file: PROJECT_CONFIG_FILENAME,
            expected_connection_file: PROJECT_CONFIG_FILENAME,
        },
        OverlaySinkTestCase {
            description: "a sink only the project file sets is decided there",
            project: "connection = 'clickhouse_prod'\nloader_schema = 'default'\n",
            local: "",
            expected_enabled: true,
            expected_decided: PROJECT_CONFIG_FILENAME,
            expected_file: PROJECT_CONFIG_FILENAME,
            expected_connection_file: PROJECT_CONFIG_FILENAME,
        },
    ];

    for test_case in test_cases {
        let mut sinks: BTreeMap<String, TargetSink> = BTreeMap::new();
        for (text, file) in [
            (test_case.project, PROJECT_CONFIG_FILENAME),
            (test_case.local, LOCAL_CONFIG_FILENAME),
        ] {
            if !text.is_empty() {
                let settings: toml::Table = toml::from_str(text).expect("settings");
                overlay_sink(&mut sinks, "serving".to_owned(), settings, file);
            }
        }

        let sink: &TargetSink = &sinks["serving"];

        assert!(
            !sink.settings.contains_key("enabled"),
            "{}: enabled reached SQLLoad's keys",
            test_case.description
        );
        assert_eq!(
            (
                sink.enabled,
                sink.decided,
                sink.file.as_str(),
                sink.connection_file
            ),
            (
                test_case.expected_enabled,
                test_case.expected_decided,
                test_case.expected_file,
                test_case.expected_connection_file
            ),
            "{}",
            test_case.description
        );
    }
}
