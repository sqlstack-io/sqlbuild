//! A location logs each distinct reason the server refuses its work requests once, not once per retry, and logs once when they are accepted again.

use std::time::Duration;

use crate::native_commands::models::WorkRefusals;
use crate::native_commands::tests::helpers::{accepted_work, refused_busy, refused_unregistered};
use crate::native_commands::tests::test_types::WorkRefusalsTestCase;

#[test]
fn given_refused_work_requests_when_counted_then_each_new_reason_and_the_recovery_are_logged_once()
{
    let test_cases = [
        WorkRefusalsTestCase {
            description: "accepted requests log nothing",
            requests: &[accepted_work, accepted_work],
            expected_logs: &[None, None],
        },
        WorkRefusalsTestCase {
            description: "retries of the same refusal log it once, and the recovery once",
            requests: &[
                refused_unregistered,
                refused_unregistered,
                refused_unregistered,
                accepted_work,
                accepted_work,
            ],
            expected_logs: &[Some(0), None, None, Some(3), None],
        },
        WorkRefusalsTestCase {
            description: "a new reason is logged, and the streak counts from its first refusal",
            requests: &[
                refused_busy,
                refused_unregistered,
                refused_unregistered,
                refused_busy,
                accepted_work,
            ],
            expected_logs: &[Some(0), Some(0), None, Some(0), Some(4)],
        },
        WorkRefusalsTestCase {
            description: "the same reason after a recovery is logged again",
            requests: &[refused_unregistered, accepted_work, refused_unregistered],
            expected_logs: &[Some(0), Some(1), Some(0)],
        },
    ];
    for test_case in test_cases {
        let start = tokio::time::Instant::now();
        let mut refusals = WorkRefusals::default();
        let logs: Vec<Option<u64>> = test_case
            .requests
            .iter()
            .zip(0_u64..)
            .map(|(request, second)| request(&mut refusals, start + Duration::from_secs(second)))
            .collect();
        assert_eq!(logs, test_case.expected_logs, "{}", test_case.description);
    }
}
