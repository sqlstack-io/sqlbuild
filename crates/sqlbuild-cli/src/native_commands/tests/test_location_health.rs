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
use crate::native_commands::_helpers::location::recall_delivery::recall_delivery_seconds;
#[cfg(unix)]
use crate::native_commands::models::{LocationCompileRequest, LocationServe};
#[cfg(unix)]
use crate::native_commands::tests::helpers::{
    location_options, recording_server, scripted_compiler,
};
use crate::native_commands::tests::test_types::HealthExitTestCase;
#[cfg(unix)]
use crate::native_commands::tests::test_types::PublishingReportTestCase;
use crate::native_commands::tests::test_types::RecallDeliveryIntervalTestCase;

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

#[test]
fn given_a_recall_delivery_interval_when_a_location_starts_then_one_that_would_skip_daily_slices_is_refused()
 {
    let refused = "invalid control-plane data: SQLBUILD_RECALL_DELIVERY_SECONDS must be a whole number of seconds from 1 to 600; \
                   passes further apart skip runs when copying them to the target's Recall store";
    let test_cases = [
        RecallDeliveryIntervalTestCase {
            description: "unset keeps the default interval",
            value: None,
            expected_seconds: Ok(None),
        },
        RecallDeliveryIntervalTestCase {
            description: "ten minutes reads every slice",
            value: Some("600"),
            expected_seconds: Ok(Some(600)),
        },
        RecallDeliveryIntervalTestCase {
            description: "a second longer skips slices",
            value: Some("601"),
            expected_seconds: Err(refused),
        },
        RecallDeliveryIntervalTestCase {
            description: "an hour skips slices",
            value: Some("3600"),
            expected_seconds: Err(refused),
        },
        RecallDeliveryIntervalTestCase {
            description: "zero is no interval",
            value: Some("0"),
            expected_seconds: Err(refused),
        },
    ];
    for test_case in test_cases {
        let value = test_case
            .value
            .map(str::to_owned)
            .ok_or(std::env::VarError::NotPresent);
        assert_eq!(
            recall_delivery_seconds(value).map_err(|error| error.to_string()),
            test_case.expected_seconds.map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}
