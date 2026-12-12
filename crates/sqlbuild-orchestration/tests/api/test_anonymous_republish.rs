//! Republish, its status and the discovered sets take requests without credentials only where the server's configuration opens them; credentials are still checked, and every other route still signs in.

use uuid::Uuid;

use crate::api::tests::anonymous_republish_helpers::{
    anonymous_statuses, facts, republish_calls, served_location,
};
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::api::tests::test_types::{
    AnonymousRepublishCredentialsTestCase, AnonymousRepublishTestCase, AnonymousRouteTestCase,
};
use crate::credentials::models::AnonymousRepublish;
use crate::store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_the_server_setting_and_a_location_override_when_republishing_without_credentials_then_only_the_location_they_open_answers()
 {
    let test_cases = [
        AnonymousRepublishTestCase {
            description: "off by default",
            allowed: false,
            overrides: &[],
            expected_responses: (401, 401, 401, None),
        },
        AnonymousRepublishTestCase {
            description: "on for the server",
            allowed: true,
            overrides: &[],
            expected_responses: (200, 200, 200, Some("anonymous from 127.0.0.1")),
        },
        AnonymousRepublishTestCase {
            description: "on for the server, off for the location",
            allowed: true,
            overrides: &[(0, false)],
            expected_responses: (401, 401, 401, None),
        },
        AnonymousRepublishTestCase {
            description: "off for the server, on for the location",
            allowed: false,
            overrides: &[(0, true)],
            expected_responses: (200, 200, 200, Some("anonymous from 127.0.0.1")),
        },
        AnonymousRepublishTestCase {
            description: "off for the server, on for another location",
            allowed: false,
            overrides: &[(1, true)],
            expected_responses: (401, 401, 401, None),
        },
        AnonymousRepublishTestCase {
            description: "on for the server, off for another location",
            allowed: true,
            overrides: &[(1, false)],
            expected_responses: (200, 200, 200, Some("anonymous from 127.0.0.1")),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite).await.expect("store");
            let store = &fixture.store;
            let location = served_location(store).await;
            let locations = [location, Uuid::now_v7()];
            let settings = AnonymousRepublish {
                allowed: test_case.allowed,
                locations: test_case
                    .overrides
                    .iter()
                    .map(|(index, open)| (locations[*index], *open))
                    .collect(),
            };
            let (authentication, facts) = facts(settings);
            let api = start_api_with_facts(store, authentication, facts).await;
            let (requested, status, discovered, requested_by) =
                republish_calls(&api.url, location, &[]).await;
            assert_eq!(
                (requested, status, discovered, requested_by.as_deref()),
                test_case.expected_responses,
                "{}",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_anonymous_republish_is_on_when_a_republish_carries_bad_credentials_then_they_are_still_refused()
 {
    let test_cases = [
        AnonymousRepublishCredentialsTestCase {
            description: "an unknown service key",
            header: ("authorization", "Bearer sqbk_unknown"),
            expected_statuses: (200, 401),
        },
        AnonymousRepublishCredentialsTestCase {
            description: "a bearer that is no key",
            header: ("authorization", "Bearer not-a-key"),
            expected_statuses: (200, 401),
        },
        AnonymousRepublishCredentialsTestCase {
            description: "a revoked or made-up session cookie",
            header: ("cookie", "__Host-sqb-session=made-up"),
            expected_statuses: (200, 401),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite).await.expect("store");
            let store = &fixture.store;
            let location = served_location(store).await;
            let (authentication, facts) = facts(AnonymousRepublish {
                allowed: true,
                ..AnonymousRepublish::default()
            });
            let api = start_api_with_facts(store, authentication, facts).await;
            let anonymous = republish_calls(&api.url, location, &[]).await;
            let credentialed = republish_calls(&api.url, location, &[test_case.header]).await;
            assert_eq!(
                (anonymous.0, credentialed.0),
                test_case.expected_statuses,
                "{}",
                test_case.description
            );
            assert_eq!(
                (credentialed.1, credentialed.2),
                (401, 401),
                "{}: its status and the discovered sets refuse the same credentials",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}

#[test]
fn given_anonymous_republish_is_on_when_any_documented_route_is_called_without_credentials_then_only_the_three_republish_routes_answer_differently()
 {
    let test_cases = [AnonymousRouteTestCase {
        description: "every route the API documents",
        expected_opened: &[
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/discovered",
            ),
            (
                "GET",
                "/api/control/locations/{location_id}/targets/{target}/republish/{request_id}",
            ),
            (
                "POST",
                "/api/control/locations/{location_id}/targets/{target}/republish",
            ),
        ],
    }];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite).await.expect("store");
            let store = &fixture.store;
            let location = served_location(store).await;
            let (authentication, closed_facts) = facts(AnonymousRepublish::default());
            let api = start_api_with_facts(store, authentication, closed_facts).await;
            let closed = anonymous_statuses(&api.url, location).await;
            stop_api(api).await;
            let (authentication, open_facts) = facts(AnonymousRepublish {
                allowed: true,
                ..AnonymousRepublish::default()
            });
            let api = start_api_with_facts(store, authentication, open_facts).await;
            let opened = anonymous_statuses(&api.url, location).await;
            stop_api(api).await;
            let changed: Vec<(&str, &str)> = closed
                .iter()
                .filter(|(route, status)| opened.get(*route) != Some(*status))
                .map(|((method, path), _)| (method.as_str(), path.as_str()))
                .collect();
            let refused_when_closed: Vec<u16> = changed
                .iter()
                .map(|(method, path)| closed[&((*method).to_owned(), (*path).to_owned())])
                .collect();
            assert_eq!(
                (changed.as_slice(), refused_when_closed),
                (
                    test_case.expected_opened,
                    vec![401; test_case.expected_opened.len()]
                ),
                "{}: {} routes checked",
                test_case.description,
                closed.len()
            );
            close_test_store(fixture).await;
        });
    }
}
