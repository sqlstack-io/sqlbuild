//! Republish, its status and the discovered sets take requests without credentials only where the server's configuration opens them and the request names the server; credentials, a trusted proxy's user included, are still checked, and every other route still signs in.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use dagnet_server::api::models::AnonymousRepublish;
use dagnet_server::api::models::{ApiAuthentication, HumanLogin};

use crate::api::tests::anonymous_republish_helpers::{
    anonymous_statuses, facts, republish_calls, served_location,
};
use crate::api::tests::helpers::{start_api_with_facts, stop_api};
use crate::api::tests::plans_helpers::person;
use crate::api::tests::test_types::{
    AnonymousAddressTestCase, AnonymousProxyTestCase, AnonymousRepublishCredentialsTestCase,
    AnonymousRepublishTestCase, AnonymousRouteTestCase,
};
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use dagnet_auth::access::main::people::bootstrap_user::bootstrap_user;
use dagnet_auth::access::models::BuiltinRole;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::{TrustedProxyAuthentication, UnknownProxyUsers};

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
            let (requested, status, discovered, requested_by, _) =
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

#[test]
fn given_anonymous_republish_is_on_when_a_request_without_credentials_names_another_host_or_origin_then_it_is_refused_and_no_answer_is_stored()
 {
    let test_cases = [
        AnonymousAddressTestCase {
            description: "the server's own host and origin",
            host_and_origin: ("control.example.com", "https://control.example.com"),
            expected_responses: (
                200,
                200,
                200,
                Some("anonymous from 127.0.0.1"),
                Some("no-store"),
            ),
        },
        AnonymousAddressTestCase {
            description: "an IP address, as a script on the network sends",
            host_and_origin: ("127.0.0.1", ""),
            expected_responses: (
                200,
                200,
                200,
                Some("anonymous from 127.0.0.1"),
                Some("no-store"),
            ),
        },
        AnonymousAddressTestCase {
            description: "an IP address from a client naming that address as its origin, as the CLI does",
            host_and_origin: ("127.0.0.1:8000", "http://127.0.0.1:8000"),
            expected_responses: (
                200,
                200,
                200,
                Some("anonymous from 127.0.0.1"),
                Some("no-store"),
            ),
        },
        AnonymousAddressTestCase {
            description: "another host, as a page that renamed the server through DNS sends",
            host_and_origin: ("orders.example.net", ""),
            expected_responses: (401, 401, 401, None, Some("no-store")),
        },
        AnonymousAddressTestCase {
            description: "the server's host from another site's page",
            host_and_origin: ("control.example.com", "https://orders.example.net"),
            expected_responses: (401, 401, 401, None, Some("no-store")),
        },
        AnonymousAddressTestCase {
            description: "an IP address from another site's page",
            host_and_origin: ("127.0.0.1", "https://orders.example.net"),
            expected_responses: (401, 401, 401, None, Some("no-store")),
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
            let (host, origin) = test_case.host_and_origin;
            let (requested, status, discovered, requested_by, caching) =
                republish_calls(&api.url, location, &[("host", host), ("origin", origin)]).await;
            assert_eq!(
                (
                    requested,
                    status,
                    discovered,
                    requested_by.as_deref(),
                    caching.as_deref()
                ),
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
fn given_anonymous_republish_is_on_behind_a_trusted_proxy_when_the_proxy_names_its_user_then_the_request_signs_in_as_that_person()
 {
    let test_cases = [
        AnonymousProxyTestCase {
            description: "a bound user republishes as their person",
            username: Some("orders-deploy"),
            expected_republish: (200, Some("orders-deploy")),
        },
        AnonymousProxyTestCase {
            description: "an unbound user is refused, not let in without credentials",
            username: Some("orders-guest"),
            expected_republish: (401, None),
        },
        AnonymousProxyTestCase {
            description: "no username header goes without credentials",
            username: None,
            expected_republish: (200, Some("anonymous from 127.0.0.1")),
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(Backend::Sqlite).await.expect("store");
            let store = &fixture.store;
            let location = served_location(store).await;
            let context = AuditContext {
                actor: "control-store-owner".into(),
                granting_role: "control-store-owner".into(),
                request_id: Uuid::now_v7(),
                ip_address: None,
            };
            let admin = bootstrap_user(store, &context, "orders-admin")
                .await
                .expect("admin");
            let deployer = person(
                store,
                (&context, admin),
                ("orders-deploy", location),
                &[BuiltinRole::Operator],
            )
            .await;
            let login = HumanLogin::TrustedProxy(TrustedProxyAuthentication {
                origin: "http://control.example.com".into(),
                allowed_hosts: Vec::new(),
                trusted_peers: BTreeSet::from(["127.0.0.1".parse().expect("proxy IP")]),
                identities: BTreeMap::from([("orders-deploy".into(), deployer)]),
                username_header: Some("X-Example-User".into()),
                display_name_header: None,
                email_header: None,
                unknown_users: UnknownProxyUsers::Reject,
                proxy_logout_url: None,
            });
            let (_, facts) = facts(AnonymousRepublish {
                allowed: true,
                ..AnonymousRepublish::default()
            });
            let api = start_api_with_facts(
                store,
                ApiAuthentication {
                    login,
                    ..ApiAuthentication::default()
                },
                facts,
            )
            .await;
            let mut headers = vec![("origin", "http://control.example.com")];
            headers.extend(test_case.username.map(|name| ("x-example-user", name)));
            let (requested, _, _, requested_by, _) =
                republish_calls(&api.url, location, &headers).await;
            assert_eq!(
                (requested, requested_by.as_deref()),
                test_case.expected_republish,
                "{}",
                test_case.description
            );
            stop_api(api).await;
            close_test_store(fixture).await;
        });
    }
}
