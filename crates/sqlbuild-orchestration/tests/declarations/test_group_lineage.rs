//! `sqb lineage job_group:` names each member's waits, the nodes behind them, and the members it feeds.

use sqlbuild_core::cli_text::models::CliStyle;

use crate::declarations::main::groups::group_lineage::group_lineage;
use crate::declarations::main::groups::render_group_lineage::render_group_lineage;
use crate::declarations::tests::helpers::{dense_member_chain, group_snapshot};
use crate::declarations::tests::test_types::{GroupLineageTestCase, LargeGroupLineageTestCase};

const PLAIN: CliStyle = CliStyle { use_color: false };

#[test]
fn given_group_members_when_listing_their_lineage_then_each_names_its_waits_the_nodes_behind_them_and_what_it_feeds()
 {
    let chain = vec![
        ("model:raw_orders", vec![]),
        ("model:stg_orders", vec!["model:raw_orders"]),
        ("model:orders", vec!["model:stg_orders"]),
    ];
    let chain_jobs = vec![
        ("load_job", vec!["model:raw_orders"]),
        ("staging_job", vec!["model:stg_orders"]),
        ("marts_job", vec!["model:orders"]),
    ];
    let test_cases = [
        GroupLineageTestCase {
            description: "every member, in run order, with direct and indirect waits apart",
            lineage: chain.clone(),
            jobs: chain_jobs.clone(),
            exclusions: vec![],
            group: "nightly",
            member: None,
            expected_output: Ok("load_job  in nightly
  feeds
    staging_job   via raw_orders

staging_job  in nightly
  waits for
    load_job   via raw_orders
  feeds
    marts_job   via stg_orders

marts_job  in nightly
  waits for
    staging_job   via stg_orders
  indirectly waits for
    load_job   through staging_job
"),
        },
        GroupLineageTestCase {
            description: "a link through a node no member builds names the path",
            lineage: vec![
                ("loader:shop_orders", vec![]),
                ("source:shop.orders", vec!["loader:shop_orders"]),
                ("model:stg_orders", vec!["source:shop.orders"]),
            ],
            jobs: vec![
                ("load_job", vec!["loader:shop_orders"]),
                ("staging_job", vec!["model:stg_orders"]),
            ],
            exclusions: vec![],
            group: "nightly",
            member: Some("staging_job"),
            expected_output: Ok("staging_job  in nightly
  waits for
    load_job   via shop_orders → shop.orders → stg_orders
"),
        },
        GroupLineageTestCase {
            description: "a link names the path through nodes no member builds, not a shorter one through another member's node",
            lineage: vec![
                ("model:events", vec![]),
                ("model:sessions", vec!["model:events"]),
                ("model:clicks", vec!["model:events"]),
                ("model:click_days", vec!["model:clicks"]),
                ("model:report", vec!["model:sessions", "model:click_days"]),
            ],
            jobs: vec![
                ("events_job", vec!["model:events"]),
                ("sessions_job", vec!["model:sessions"]),
                ("report_job", vec!["model:report"]),
            ],
            exclusions: vec![],
            group: "nightly",
            member: Some("report_job"),
            expected_output: Ok("report_job  in nightly
  waits for
    events_job     via events → clicks → click_days → report
    sessions_job   via sessions
"),
        },
        GroupLineageTestCase {
            description: "an indirect wait goes through the first direct wait, by name, that reaches it",
            lineage: vec![
                ("model:c", vec![]),
                ("model:b", vec!["model:c"]),
                ("model:a", vec!["model:b"]),
                ("model:m", vec!["model:a", "model:b"]),
            ],
            jobs: vec![
                ("c_job", vec!["model:c"]),
                ("b_job", vec!["model:b"]),
                ("a_job", vec!["model:a"]),
                ("m_job", vec!["model:m"]),
            ],
            exclusions: vec![],
            group: "nightly",
            member: Some("m_job"),
            expected_output: Ok("m_job  in nightly
  waits for
    a_job   via a
    b_job   via b
  indirectly waits for
    c_job   through a_job
"),
        },
        GroupLineageTestCase {
            description: "an excluded upstream member is listed apart, with its link",
            lineage: chain.clone(),
            jobs: chain_jobs.clone(),
            exclusions: vec![("staging_job", vec!["load_job"])],
            group: "nightly",
            member: Some("staging_job"),
            expected_output: Ok("staging_job  in nightly
  feeds
    marts_job   via stg_orders
  doesn't wait for (wait_for exclude)
    load_job   via raw_orders
"),
        },
        GroupLineageTestCase {
            description: "a job outside the group is refused",
            lineage: chain.clone(),
            jobs: chain_jobs.clone(),
            exclusions: vec![],
            group: "nightly",
            member: Some("orders_job"),
            expected_output: Err("orders_job is not a member of job group nightly"),
        },
        GroupLineageTestCase {
            description: "an unknown group is refused",
            lineage: chain,
            jobs: chain_jobs,
            exclusions: vec![],
            group: "weekly",
            member: None,
            expected_output: Err("no job group named weekly"),
        },
    ];
    for test_case in test_cases {
        let snapshot = group_snapshot(&test_case.lineage, &test_case.jobs, &test_case.exclusions);
        assert_eq!(
            group_lineage(&snapshot, test_case.group, test_case.member)
                .map(|lineage| render_group_lineage(&lineage, false, PLAIN)),
            test_case
                .expected_output
                .map(str::to_owned)
                .map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_large_group_with_dense_lineage_between_members_when_listing_its_lineage_then_every_path_is_named_within_the_time_limit()
 {
    let test_cases = [LargeGroupLineageTestCase {
        description: "20 members of 20 nodes each, 50 unselected nodes between each pair",
        members: 20,
        nodes_per_member: 20,
        nodes_between: 50,
        expected_paths: 19 * 20 * 20,
        expected_limit: std::time::Duration::from_secs(2),
    }];
    for test_case in test_cases {
        let snapshot = dense_member_chain(
            test_case.members,
            (test_case.nodes_per_member, test_case.nodes_between),
        );

        let started = std::time::Instant::now();
        let listed = group_lineage(&snapshot, "nightly", None).expect("group lineage");
        let rendered = render_group_lineage(&listed, false, PLAIN);
        let elapsed = started.elapsed();

        let paths: usize = listed
            .members
            .iter()
            .flat_map(|member| &member.waits_for)
            .map(|link| link.via.len())
            .sum();
        assert_eq!(paths, test_case.expected_paths, "{}", test_case.description);
        assert!(!rendered.is_empty(), "{}", test_case.description);
        assert!(
            elapsed < test_case.expected_limit,
            "{}: took {elapsed:?}",
            test_case.description
        );
    }
}
