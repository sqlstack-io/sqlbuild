//! `sqb location health` exits non-zero while a restarted location loads, so a deploy waits for the new code.

#[cfg(unix)]
use std::time::Duration;

use sqlbuild_orchestration::platform::models::LocationState;
#[cfg(unix)]
use uuid::Uuid;

#[cfg(unix)]
use crate::native_commands::_helpers::location::compiler_publish::publish;
#[cfg(unix)]
use crate::native_commands::_helpers::location::discovery_state::LocationDiscovery;
use crate::native_commands::_helpers::location::health::health_exit_code;
#[cfg(unix)]
use crate::native_commands::models::{LocationCompileRequest, LocationServe};
#[cfg(unix)]
use crate::native_commands::tests::helpers::{
    location_options, recording_server, scripted_compiler,
};
use crate::native_commands::tests::test_types::HealthExitTestCase;
#[cfg(unix)]
use crate::native_commands::tests::test_types::PublishingReportTestCase;

#[test]
fn given_each_location_state_when_health_exits_then_only_healthy_or_an_allowed_start_exits_zero() {
    let test_cases = [
        HealthExitTestCase {
            description: "the newest instance is loading",
            state: LocationState::Starting,
            allow_starting: false,
            expected_code: 3,
        },
        HealthExitTestCase {
            description: "the newest instance is loading, for a container health check",
            state: LocationState::Starting,
            allow_starting: true,
            expected_code: 0,
        },
        HealthExitTestCase {
            description: "the newest instance is sending its first load",
            state: LocationState::Publishing,
            allow_starting: false,
            expected_code: 3,
        },
        HealthExitTestCase {
            description: "the newest instance is sending its first load, for a container health check",
            state: LocationState::Publishing,
            allow_starting: true,
            expected_code: 0,
        },
        HealthExitTestCase {
            description: "its load failed, for a container health check too",
            state: LocationState::FallingBack,
            allow_starting: true,
            expected_code: 1,
        },
        HealthExitTestCase {
            description: "its load failed",
            state: LocationState::FallingBack,
            allow_starting: false,
            expected_code: 1,
        },
        HealthExitTestCase {
            description: "no instance checked in",
            state: LocationState::Broken,
            allow_starting: false,
            expected_code: 1,
        },
        HealthExitTestCase {
            description: "a provider secret is unset",
            state: LocationState::MissingSecrets,
            allow_starting: false,
            expected_code: 1,
        },
        HealthExitTestCase {
            description: "loaded",
            state: LocationState::Healthy,
            allow_starting: false,
            expected_code: 0,
        },
        HealthExitTestCase {
            description: "loaded, but the connection check failed",
            state: LocationState::Degraded,
            allow_starting: false,
            expected_code: 1,
        },
        HealthExitTestCase {
            description: "loaded, but a discover function failed",
            state: LocationState::DiscoveryFailed,
            allow_starting: false,
            expected_code: 1,
        },
        HealthExitTestCase {
            description: "loaded, but the plan of what changed failed",
            state: LocationState::ChangePlanFailed,
            allow_starting: false,
            expected_code: 1,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            health_exit_code(test_case.state, test_case.allow_starting),
            test_case.expected_code,
            "{}",
            test_case.description
        );
    }
}

#[cfg(unix)]
#[test]
fn given_a_runtime_that_announces_its_publication_when_the_location_publishes_then_it_reports_publishing()
 {
    let reply = r#"{"published":null,"rules":null,"discovered":{},"discover_files":{},"error":"synthetic"}"#;
    let test_cases = [
        PublishingReportTestCase {
            description: "the runtime announces the compiled generation before it sends it",
            script: "read request; echo '{\"publish_progress\":{\"generation\":4}}'; sleep 1; echo '{REPLY}'; exec sleep 600",
            expected_publishing: &[4],
        },
        PublishingReportTestCase {
            description: "a runtime that replies without announcing reports nothing",
            script: "read request; echo '{REPLY}'; exec sleep 600",
            expected_publishing: &[],
        },
    ];

    for test_case in test_cases {
        let script: String = test_case.script.replace("{REPLY}", reply);
        let publishing: Vec<i64> = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(async {
                let directory = tempfile::tempdir().expect("temporary directory");
                let (server_url, bodies) = recording_server().await;
                let options = LocationServe {
                    server_url,
                    ..location_options(directory.path())
                };
                let (republish, _controls) = tokio::sync::watch::channel(Default::default());
                let (reply, replied) = tokio::sync::oneshot::channel();
                let request = LocationCompileRequest {
                    generation: 4,
                    python_sources: Vec::new(),
                    reply,
                };
                let mut discovery = LocationDiscovery::default();
                let (compiler, carried_on) = tokio::time::timeout(
                    Duration::from_secs(10),
                    publish(
                        (&options, directory.path()),
                        Some(scripted_compiler(&script)),
                        (request, &[]),
                        (&mut discovery, (&republish, ("synthetic", Uuid::nil()))),
                    ),
                )
                .await
                .expect("the publication ends")
                .expect("the runtime answers");
                assert!(
                    carried_on && compiler.is_some(),
                    "{}",
                    test_case.description
                );
                replied
                    .await
                    .expect("the requester hears back")
                    .expect("the runtime's reply decodes");
                let bodies = bodies.lock().expect("received bodies").clone();
                bodies
                    .iter()
                    .filter(|body| body["health"]["kind"] == "publishing")
                    .map(|body| body["health"]["generation"].as_i64().expect("generation"))
                    .collect()
            });

        assert_eq!(
            publishing, test_case.expected_publishing,
            "{}",
            test_case.description
        );
    }
}
