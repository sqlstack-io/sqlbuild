//! A person's retry of a failed member, sent to the server's API while another member of the group is still running and reporting, is accepted: the group changing under the plan doesn't refuse it.

use crate::api::models::ServerFacts;
use crate::api::tests::helpers::start_api_with_facts;
use crate::control_store::tests::store_helpers::{close_test_store, open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_core::runs::models::RetryMemberScope;
use crate::runs::tests::helpers::rows;
use crate::runs::tests::retry_helpers::{
    PERSON_HOST, fail_load, member_retry, retry_while_reporting, start_group_case, view_only,
};
use crate::runs::tests::test_types::BusyGroupMemberRetryTestCase;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::api::models::{ApiAuthentication, HumanLogin};
use dagnet_store::store::models::Parameter;

#[test]
fn given_a_member_still_reporting_progress_when_a_person_retries_a_failed_one_through_the_api_then_the_retry_is_accepted()
 {
    let test_cases = [
        BusyGroupMemberRetryTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_answer: (200, true),
            expected_attempts: &["failed", "queued"],
        },
        BusyGroupMemberRetryTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_answer: (200, true),
            expected_attempts: &["failed", "queued"],
        },
    ];
    let mut completed = 0;
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let started = start_group_case(
                store,
                ("member_retry_while_others_report.json", false, view_only()),
            )
            .await;
            let (first, _) = fail_load(store, &started).await;
            let api = start_api_with_facts(
                store,
                ApiAuthentication {
                    login: HumanLogin::Password(format!("https://{PERSON_HOST}")),
                    ..ApiAuthentication::default()
                },
                ServerFacts::default(),
            )
            .await;
            let answer = retry_while_reporting(
                store,
                (&api.url, &started),
                (
                    &member_retry(&started, ("loads_job", RetryMemberScope::UnfinishedNodes)),
                    (&first["products_job"], "products"),
                ),
            )
            .await;
            let attempts: Vec<String> = rows(
                store,
                "SELECT status FROM sqb_runs WHERE parent_run_id=$1 AND job_key='loads_job' ORDER BY queued_at, run_id",
                vec![Parameter::Id(started.group)],
            )
            .await
            .iter()
            .map(|row| row["status"].as_str().unwrap_or_default().to_owned())
            .collect();

            assert_eq!(
                (answer, attempts),
                (
                    test_case.expected_answer,
                    test_case
                        .expected_attempts
                        .iter()
                        .map(|status| (*status).to_owned())
                        .collect()
                ),
                "{}: the server accepts the person's retry and queues the member's next attempt, however often another member reports",
                test_case.description
            );
            close_test_store(fixture).await;
            completed += 1;
        });
    }
    assert_eq!(completed, 2, "every case runs on both backends");
}
