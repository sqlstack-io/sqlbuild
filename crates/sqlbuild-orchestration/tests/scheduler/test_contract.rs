use crate::control_store::tests::store_helpers::run;
use crate::control_store::tests::store_test_types::Backend;
use crate::scheduler::tests::contracts::helpers::{
    leadership_contract, renewal_while_lease_row_held, renewals_while_writer_held,
};
use crate::scheduler::tests::contracts::test_types::{
    BusyWriterLeaseTestCase, HeldLeaseRowTestCase, LeadershipTestCase,
};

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
fn given_another_writer_holding_the_lock_past_the_lease_ttl_when_the_scheduler_renews_then_it_keeps_leading()
 {
    let test_cases = [BusyWriterLeaseTestCase {
        description: "PostgreSQL, the writer held for 35 s against a 30 s lease",
        backend: Backend::Postgres,
        hold: std::time::Duration::from_secs(35),
        expected_outcome: (vec![true; 7], true),
    }];
    for test_case in test_cases {
        let Some(observed) = run(renewals_while_writer_held(
            test_case.backend,
            test_case.hold,
        )) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_another_session_holding_the_lease_row_when_the_scheduler_renews_then_it_waits_out_the_lock()
 {
    let test_cases = [HeldLeaseRowTestCase {
        description: "PostgreSQL, a standby's takeover statement holds the row past the renewal's lock wait",
        backend: Backend::Postgres,
        expected_outcome: (true, true),
    }];
    for test_case in test_cases {
        let Some(observed) = run(renewal_while_lease_row_held(test_case.backend)) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}
