//! PostgreSQL holds every server session to a statement and an idle-in-transaction limit, and a session it cuts off is reported.

use crate::control_store::tests::session_limits::helpers::{
    cut_off_session, read_after_cancelled_read, session_limits,
};
use crate::control_store::tests::session_limits::test_types::{
    CancelledReadTestCase, CutOffReport, CutOffTestCase, SessionLimitTestCase,
};
use crate::control_store::tests::store_helpers::run;
use dagnet_store::causes::models::ControlCauseCase;
use dagnet_store::store::models::TransactionMode;

#[test]
fn given_a_pooled_session_when_a_transaction_begins_then_postgres_holds_it_to_the_server_limits() {
    let test_cases = [
        SessionLimitTestCase {
            description: "a read keeps the session limits",
            mode: TransactionMode::Read,
            expected_limits: ("5min", "2min"),
        },
        SessionLimitTestCase {
            description: "a write keeps the session limits",
            mode: TransactionMode::Write,
            expected_limits: ("5min", "2min"),
        },
        SessionLimitTestCase {
            description: "a migration gets the long limits",
            mode: TransactionMode::Migrate,
            expected_limits: ("30min", "30min"),
        },
    ];
    for test_case in test_cases {
        let Some((statement, idle)) = run(session_limits(test_case.mode)) else {
            continue;
        };
        assert_eq!(
            (statement.as_str(), idle.as_str()),
            test_case.expected_limits,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_session_past_its_limit_when_postgres_cuts_it_off_then_health_and_a_platform_event_report_it()
 {
    let test_cases = [
        // PostgreSQL sends an idle cut-off's FATAL and closes; the next query draws a reset, and
        // Windows drops received data on a reset, so its client sees only the reset.
        #[cfg(not(windows))]
        CutOffTestCase {
            description: "a transaction left idle past its limit",
            session: (
                TransactionMode::Read,
                "SET LOCAL idle_in_transaction_session_timeout = 300",
                1500,
                "SELECT 1 AS one",
            ),
            expected_report: CutOffReport {
                cause: Some(ControlCauseCase::SessionCutOff),
                reported: true,
                health: Some(ControlCauseCase::SessionCutOff),
                events: vec![true],
            },
        },
        CutOffTestCase {
            description: "a write statement that ran past its limit",
            session: (
                TransactionMode::Write,
                "SET LOCAL statement_timeout = 300",
                0,
                "SELECT pg_sleep(3)",
            ),
            expected_report: CutOffReport {
                cause: Some(ControlCauseCase::SessionCutOff),
                reported: true,
                health: Some(ControlCauseCase::SessionCutOff),
                events: vec![false],
            },
        },
        // A slow read, such as a page's list of a large run's statements, fails on its own: the
        // database answered, so the control database stays healthy and no outage is recorded.
        CutOffTestCase {
            description: "a read statement that ran past its limit",
            session: (
                TransactionMode::Read,
                "SET LOCAL statement_timeout = 300",
                0,
                "SELECT pg_sleep(3)",
            ),
            expected_report: CutOffReport {
                cause: Some(ControlCauseCase::SessionCutOff),
                reported: false,
                health: None,
                events: vec![],
            },
        },
    ];
    for test_case in test_cases {
        let Some(observed) = run(cut_off_session(test_case.session)) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_report,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_read_cancelled_while_beginning_when_its_session_is_reused_then_the_next_read_succeeds() {
    let test_cases = [CancelledReadTestCase {
        description: "a Recall read dropped before BEGIN's reply, then a heartbeat on the session",
        view: "invocations",
        expected_read: Ok(0),
    }];
    for test_case in test_cases {
        let Some(read) = run(read_after_cancelled_read(test_case.view)) else {
            continue;
        };
        assert_eq!(
            read.map_err(|error| error.to_string()),
            test_case.expected_read,
            "{}",
            test_case.description
        );
    }
}
