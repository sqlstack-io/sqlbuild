use crate::scheduler::tests::contracts::helpers::{
    leadership_contract, renewal_behind_queued_writers,
};
use crate::scheduler::tests::contracts::test_types::{
    LeadershipTestCase, QueuedWritersLeaseTestCase,
};
use crate::store::tests::store_helpers::run;
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_two_schedulers_when_leadership_expires_then_only_the_new_epoch_can_renew() {
    let test_cases = [
        LeadershipTestCase {
            description: "SQLite contenders and takeover",
            backend: Backend::Sqlite,
            expected_epoch: 2,
        },
        LeadershipTestCase {
            description: "PostgreSQL contenders and takeover",
            backend: Backend::Postgres,
            expected_epoch: 2,
        },
    ];
    for test_case in test_cases {
        let observed = run(leadership_contract(test_case.backend));
        assert!(
            observed.is_none_or(|epoch| epoch == test_case.expected_epoch),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_ordinary_writers_queued_for_the_writer_when_the_scheduler_renews_then_it_goes_ahead_of_them()
 {
    let queue = (8, std::time::Duration::from_secs(1));
    let test_cases = [
        QueuedWritersLeaseTestCase {
            description: "SQLite, eight writers queued, each holding the writer for 1 s",
            backend: Backend::Sqlite,
            queue,
            expected_holds_at_most: 2,
        },
        QueuedWritersLeaseTestCase {
            description: "PostgreSQL, eight writers queued, each holding the writer for 1 s",
            backend: Backend::Postgres,
            queue,
            expected_holds_at_most: 2,
        },
    ];
    for test_case in test_cases {
        let Some(holds) = run(renewal_behind_queued_writers(
            test_case.backend,
            test_case.queue,
        )) else {
            continue;
        };
        assert!(
            holds <= test_case.expected_holds_at_most,
            "{}: the renewal waited {holds} holds",
            test_case.description
        );
    }
}
