//! A server's pool takes the size its installation sets, or one that grows with its workers, and never more than the database leaves it.

use std::num::NonZeroU32;

use crate::control_store::models::ControlPool;
use crate::control_store::tests::pool_size::helpers::opened_pools;
use crate::control_store::tests::pool_size::test_types::{ControlPoolTestCase, OpenPoolTestCase};
use crate::control_store::tests::store_helpers::run;

#[test]
fn given_a_server_configuration_when_sizing_its_pool_then_a_set_size_wins_and_the_default_grows_with_workers()
 {
    let test_cases = [
        ControlPoolTestCase {
            description: "no launchers keeps ten connections",
            configured: (None, 0),
            expected_pool: ControlPool {
                connections: 10,
                configured: false,
            },
        },
        ControlPoolTestCase {
            description: "eight workers add two connections each",
            configured: (None, 8),
            expected_pool: ControlPool {
                connections: 26,
                configured: false,
            },
        },
        ControlPoolTestCase {
            description: "a set size wins over the workers",
            configured: (Some(40), 8),
            expected_pool: ControlPool {
                connections: 40,
                configured: true,
            },
        },
        ControlPoolTestCase {
            description: "a set size below the default stays",
            configured: (Some(4), 8),
            expected_pool: ControlPool {
                connections: 4,
                configured: true,
            },
        },
    ];
    for test_case in test_cases {
        let (connections, workers) = test_case.configured;
        assert_eq!(
            ControlPool::for_server(connections.and_then(NonZeroU32::new), workers),
            test_case.expected_pool,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_pool_size_when_a_server_opens_postgres_then_it_opens_that_many_unless_the_database_allows_fewer()
 {
    let test_cases = [
        OpenPoolTestCase {
            description: "a set size the database allows is the pool's limit",
            pool: |_| ControlPool {
                connections: 3,
                configured: true,
            },
            expected_outcome: |_| Ok(3),
        },
        OpenPoolTestCase {
            description: "a derived size is lowered to what the database allows",
            pool: |available| ControlPool {
                connections: available + 50,
                configured: false,
            },
            expected_outcome: Ok,
        },
        OpenPoolTestCase {
            description: "a set size past what the database allows is refused",
            pool: |available| ControlPool {
                connections: available + 1,
                configured: true,
            },
            expected_outcome: |available| {
                Err(format!(
                    "invalid control-plane data: [server] database_connections is {}, but the \
                     control database allows {available} connections",
                    available + 1
                ))
            },
        },
    ];
    let Some((available, outcomes)) = run(opened_pools(
        test_cases.iter().map(|test_case| test_case.pool).collect(),
    )) else {
        return;
    };
    let mut outcomes = outcomes.into_iter();
    for test_case in test_cases {
        let outcome: Result<u32, String> = outcomes.next().expect("one outcome per case");
        assert_eq!(
            outcome.map_err(|message| message
                .chars()
                .take_while(|&c| c != '(')
                .collect::<String>()
                .trim_end()
                .to_owned()),
            (test_case.expected_outcome)(available),
            "{}",
            test_case.description
        );
    }
}
