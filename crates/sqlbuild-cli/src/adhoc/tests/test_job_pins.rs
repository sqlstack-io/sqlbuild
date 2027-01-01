//! A build naming jobs pins each to the frozen nodes it gives settings to, as `sqb build` decides them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlbuild_orchestration::runs::models::{PastRunResults, PublishedJobs};
use sqlbuild_orchestration::runs::types::PastRuns;

use crate::adhoc::main::adhoc_planner::adhoc_planner;
use crate::adhoc::tests::helpers::{
    audited_reports_publication, expected_pins, failed_reports_run, merged_groups, named_jobs,
    nightly_pin, resource, split_group, weekly_pin,
};
use crate::adhoc::tests::test_types::{
    CheckJobsTestCase, FunctionPinTestCase, GroupAuditRerunTestCase, GroupMemberCommandTestCase,
    JobPinTestCase, NamedJobsTestCase,
};

#[test]
fn given_a_build_naming_jobs_when_planned_then_each_is_pinned_to_the_nodes_it_gives_settings_to() {
    let resources = [
        resource("model:orders", &[], &["daily"], None),
        resource("model:order_totals", &["model:orders"], &["daily"], None),
        resource("model:customers", &[], &[], None),
        resource("model:nightly", &[], &["daily"], None),
    ];
    let keys =
        |keys: &[&str]| -> BTreeSet<String> { keys.iter().map(|key| (*key).to_owned()).collect() };
    let settings = |value: Value| -> BTreeMap<String, Value> {
        serde_json::from_value(value).expect("settings")
    };
    let jobs = PublishedJobs {
        selections: BTreeMap::from([
            (
                "nightly".to_owned(),
                keys(&["model:order_totals", "model:orders"]),
            ),
            ("weekly".to_owned(), keys(&["model:customers"])),
            ("south".to_owned(), keys(&["model:customers"])),
            ("keep_orders".to_owned(), keys(&["model:orders"])),
            (
                "reports".to_owned(),
                keys(&["model:customers", "model:order_totals", "model:orders"]),
            ),
        ]),
        groups: BTreeMap::from([(
            "reports".to_owned(),
            vec!["nightly".to_owned(), "weekly".to_owned()],
        )]),
        settings: BTreeMap::from([
            (
                "nightly".to_owned(),
                settings(
                    json!({"concurrency": 1, "full_refresh": true, "vars": {"region": "north"}}),
                ),
            ),
            (
                "weekly".to_owned(),
                settings(json!({"vars": {"region": "north"}, "warehouse": "REPORTS_XS"})),
            ),
            (
                "south".to_owned(),
                settings(json!({"vars": {"region": "south"}})),
            ),
            (
                "keep_orders".to_owned(),
                settings(json!({"full_refresh": false, "vars": {"region": "north"}})),
            ),
        ]),
        files: [
            ("nightly", "jobs/daily/nightly"),
            ("weekly", "jobs/daily/weekly"),
            ("south", "jobs/south"),
            ("keep_orders", "jobs/keep_orders"),
            ("reports", "job_groups/reports"),
        ]
        .into_iter()
        .map(|(run, file)| (run.to_owned(), format!("orchestration/{file}.toml")))
        .collect(),
        ..Default::default()
    };
    let north = json!({"vars": {"region": "north"}});
    let test_cases = [
        JobPinTestCase {
            description: "a named job pins its nodes and gives its build-wide vars",
            command: &["build", "--select", "job:nightly"],
            expected_plan: Ok((
                &["model:order_totals", "model:orders"],
                json!({"nightly": nightly_pin(&["model:order_totals", "model:orders"])}),
                north.clone(),
            )),
        },
        JobPinTestCase {
            description: "a jobpath: folder pins each job declared in it, as job: does",
            command: &["build", "--select", "jobpath:daily"],
            expected_plan: Ok((
                &["model:customers", "model:order_totals", "model:orders"],
                json!({
                    "nightly": nightly_pin(&["model:order_totals", "model:orders"]),
                    "weekly": weekly_pin(&["model:customers"]),
                }),
                north.clone(),
            )),
        },
        JobPinTestCase {
            description: "an intersection pins only the nodes its token selects",
            command: &["build", "--select", "job:nightly,orders"],
            expected_plan: Ok((
                &["model:orders"],
                json!({"nightly": nightly_pin(&["model:orders"])}),
                north.clone(),
            )),
        },
        JobPinTestCase {
            description: "an excluded node is not pinned",
            command: &[
                "build",
                "--select",
                "job:nightly",
                "--exclude",
                "order_totals",
            ],
            expected_plan: Ok((
                &["model:orders"],
                json!({"nightly": nightly_pin(&["model:orders"])}),
                north.clone(),
            )),
        },
        JobPinTestCase {
            description: "a group pins each of its jobs",
            command: &["build", "--select", "job_group:reports"],
            expected_plan: Ok((
                &["model:customers", "model:order_totals", "model:orders"],
                json!({
                    "nightly": nightly_pin(&["model:order_totals", "model:orders"]),
                    "weekly": weekly_pin(&["model:customers"]),
                }),
                north.clone(),
            )),
        },
        JobPinTestCase {
            description: "a named job left with none of its nodes stays pinned for its build-wide settings, its warehouse among them",
            command: &[
                "build",
                "--select",
                "job:weekly",
                "orders",
                "--exclude",
                "customers",
            ],
            expected_plan: Ok((
                &["model:orders"],
                json!({"weekly": weekly_pin(&[])}),
                json!({"vars": {"region": "north"}, "warehouse": "REPORTS_XS"}),
            )),
        },
        JobPinTestCase {
            description: "typed vars replace the jobs' vars",
            command: &[
                "build",
                "--select",
                "job:nightly",
                "--vars",
                "{\"region\": \"east\"}",
            ],
            expected_plan: Ok((
                &["model:order_totals", "model:orders"],
                json!({"nightly": nightly_pin(&["model:order_totals", "model:orders"])}),
                json!({}),
            )),
        },
        JobPinTestCase {
            description: "a tag selecting the model named like a job pins no job",
            command: &["build", "--select", "tag:daily"],
            expected_plan: Ok((
                &["model:nightly", "model:order_totals", "model:orders"],
                json!({}),
                json!({}),
            )),
        },
        JobPinTestCase {
            description: "a test run takes no job settings",
            command: &["test", "--select", "job:nightly"],
            expected_plan: Ok((
                &["model:order_totals", "model:orders"],
                json!({}),
                json!({}),
            )),
        },
        JobPinTestCase {
            description: "named jobs that set vars differently are refused, as the build would",
            command: &["build", "--select", "job:nightly", "job:south"],
            expected_plan: Err("set vars differently"),
        },
        JobPinTestCase {
            description: "named jobs that give one node different values are refused with S027, as the build would",
            command: &["build", "--select", "job:nightly", "job:keep_orders"],
            expected_plan: Err("S027: "),
        },
    ];
    let publication = adhoc_planner().prepare(resources.to_vec(), jobs);
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let planned = publication
            .plan(&command, &PastRuns::new())
            .map(|plan| {
                (
                    plan.selection.into_iter().collect::<Vec<String>>(),
                    json!(plan.jobs),
                    json!(plan.job_settings),
                )
            })
            .map_err(|refusal| {
                test_case
                    .expected_plan
                    .as_ref()
                    .err()
                    .filter(|fragment| refusal.contains(**fragment))
                    .map_or(refusal.clone(), |fragment| (*fragment).to_owned())
            });
        assert_eq!(
            planned,
            expected_pins(test_case.expected_plan),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_jobs_reaching_a_function_when_planned_then_only_a_job_naming_it_gives_it_settings() {
    let resources = [
        resource("udf:parse_ts", &[], &[], None),
        resource("model:orders", &["udf:parse_ts"], &[], None),
        resource("model:refunds", &["udf:parse_ts"], &[], None),
    ];
    let job = |selection: &[&str], warehouse: &str, written: &str| {
        let selection: BTreeSet<String> = selection.iter().map(|key| (*key).to_owned()).collect();
        let settings = BTreeMap::from([("warehouse".to_owned(), json!(warehouse))]);
        let written = (vec![written.to_owned()], Vec::new());
        (selection, settings, written)
    };
    let declared = [
        (
            "orders_medium",
            job(&["model:orders", "udf:parse_ts"], "MEDIUM", "+orders"),
        ),
        (
            "refunds_large",
            job(&["model:refunds", "udf:parse_ts"], "LARGE", "+refunds"),
        ),
        ("parse_medium", job(&["udf:parse_ts"], "MEDIUM", "parse_ts")),
        (
            "parse_large",
            job(&["udf:parse_ts"], "LARGE", "kind:function"),
        ),
    ];
    let mut jobs = PublishedJobs::default();
    for (name, (selection, settings, written)) in declared {
        jobs.selections.insert(name.to_owned(), selection);
        jobs.settings.insert(name.to_owned(), settings);
        jobs.written.insert(name.to_owned(), written);
    }
    let pin = |selection: &[&str], warehouse: &str| json!({"selection": selection, "settings": {"warehouse": warehouse}});
    let test_cases = [
        FunctionPinTestCase {
            description: "two jobs whose + reaches one UDF on different warehouses pin only their models",
            select: &["job:orders_medium", "job:refunds_large"],
            expected_plan: Ok(json!({
                "orders_medium": pin(&["model:orders"], "MEDIUM"),
                "refunds_large": pin(&["model:refunds"], "LARGE"),
            })),
        },
        FunctionPinTestCase {
            description: "two jobs naming one UDF on different warehouses are refused with S027",
            select: &["job:parse_medium", "job:parse_large"],
            expected_plan: Err(
                "S027: udf:parse_ts is selected through jobs parse_medium and parse_large",
            ),
        },
    ];
    let publication = adhoc_planner().prepare(resources.to_vec(), jobs);
    for test_case in test_cases {
        let mut command: Vec<String> = vec!["build".to_owned(), "--select".to_owned()];
        command.extend(test_case.select.iter().map(|token| (*token).to_owned()));
        let planned: Result<Value, String> = publication
            .plan(&command, &PastRuns::new())
            .map(|plan| json!(plan.jobs));
        assert_eq!(
            planned.map_err(|refusal| refusal.split(',').next().unwrap_or_default().to_owned()),
            test_case.expected_plan.map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_jobs_giving_a_checks_assets_different_values_when_planned_then_the_check_is_refused() {
    let resources = [
        resource("asset:orders_file", &[], &[], Some("python/nodes")),
        resource("asset:refunds_file", &[], &[], Some("python/nodes")),
        resource(
            "check:files_match",
            &["asset:orders_file", "asset:refunds_file"],
            &[],
            Some("python/nodes"),
        ),
    ];
    let mut jobs = PublishedJobs::default();
    for (name, asset, warehouse) in [
        ("orders_export", "asset:orders_file", "LARGE"),
        ("refunds_export", "asset:refunds_file", "SMALL"),
    ] {
        jobs.selections
            .insert(name.to_owned(), BTreeSet::from([asset.to_owned()]));
        jobs.settings.insert(
            name.to_owned(),
            BTreeMap::from([("warehouse".to_owned(), json!(warehouse))]),
        );
    }
    let publication = adhoc_planner().prepare(resources.to_vec(), jobs);
    let test_cases = [CheckJobsTestCase {
        description: "a check takes the jobs of the assets it checks, so a server build refuses it as a local build does",
        expected_jobs: Err(
            "S027: check:files_match is selected through jobs orders_export and refunds_export",
        ),
    }];
    for test_case in test_cases {
        let command: Vec<String> = [
            "build",
            "--select",
            "job:orders_export",
            "job:refunds_export",
        ]
        .map(str::to_owned)
        .to_vec();
        let planned: Result<Value, String> = publication
            .plan(&command, &PastRuns::new())
            .map(|plan| json!(plan.jobs));
        assert_eq!(
            planned.map_err(|refusal| refusal.split(',').next().unwrap_or_default().to_owned()),
            test_case.expected_jobs.map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_build_resolving_to_job_groups_when_split_then_one_group_splits_per_member_and_any_other_is_merged()
 {
    let keys =
        |keys: &[&str]| -> BTreeSet<String> { keys.iter().map(|key| (*key).to_owned()).collect() };
    let jobs = PublishedJobs {
        selections: BTreeMap::from([
            (
                "nightly".to_owned(),
                keys(&["model:order_totals", "model:orders"]),
            ),
            ("weekly".to_owned(), keys(&["model:customers"])),
            (
                "reports".to_owned(),
                keys(&["model:customers", "model:order_totals", "model:orders"]),
            ),
            ("rollups".to_owned(), keys(&["model:customers"])),
            ("7".to_owned(), keys(&["model:customers"])),
        ]),
        groups: BTreeMap::from([
            (
                "reports".to_owned(),
                vec!["nightly".to_owned(), "weekly".to_owned()],
            ),
            ("rollups".to_owned(), vec!["weekly".to_owned()]),
            ("7".to_owned(), vec!["weekly".to_owned()]),
        ]),
        ..Default::default()
    };
    let publication = adhoc_planner().prepare(
        vec![
            resource("model:orders", &[], &["daily"], None),
            resource("model:order_totals", &["model:orders"], &["daily"], None),
            resource("model:customers", &[], &[], None),
        ],
        jobs,
    );
    let both = || {
        Some(split_group(
            "reports",
            &[
                ("nightly", &["build", "--select", "job:nightly"]),
                ("weekly", &["build", "--select", "job:weekly"]),
            ],
        ))
    };
    let past = PastRuns::from([(
        "01a1d3b9".to_owned(),
        PastRunResults {
            run_id: uuid::Uuid::nil(),
            selected: keys(&["model:customers", "model:orders"]),
            failed: keys(&["model:customers"]),
            skipped: BTreeSet::new(),
            ..Default::default()
        },
    )]);
    let test_cases = [
        GroupMemberCommandTestCase {
            description: "a group by --select keeps the other flags",
            command: &["build", "--select", "job_group:reports", "--full-refresh"],
            expected_grouping: Some(split_group(
                "reports",
                &[
                    (
                        "nightly",
                        &["build", "--select", "job:nightly", "--full-refresh"],
                    ),
                    (
                        "weekly",
                        &["build", "--select", "job:weekly", "--full-refresh"],
                    ),
                ],
            )),
        },
        GroupMemberCommandTestCase {
            description: "a positional group",
            command: &["build", "--select", "job_group:reports"],
            expected_grouping: both(),
        },
        GroupMemberCommandTestCase {
            description: "a narrowed group leaves out a member the narrowing empties",
            command: &["build", "--select", "job_group:reports,tag:daily"],
            expected_grouping: Some(split_group(
                "reports",
                &[("nightly", &["build", "--select", "job:nightly,tag:daily"])],
            )),
        },
        GroupMemberCommandTestCase {
            description: "a repeated group is the group once",
            command: &[
                "build",
                "--select",
                "job_group:reports",
                "--select",
                "job_group:reports",
            ],
            expected_grouping: Some(split_group(
                "reports",
                &[
                    (
                        "nightly",
                        &[
                            "build",
                            "--select",
                            "job:nightly",
                            "--select",
                            "job:nightly",
                        ],
                    ),
                    (
                        "weekly",
                        &["build", "--select", "job:weekly", "--select", "job:weekly"],
                    ),
                ],
            )),
        },
        GroupMemberCommandTestCase {
            description: "a group attached to the short option",
            command: &["build", "-sjob_group:reports"],
            expected_grouping: Some(split_group(
                "reports",
                &[
                    ("nightly", &["build", "-sjob:nightly"]),
                    ("weekly", &["build", "-sjob:weekly"]),
                ],
            )),
        },
        GroupMemberCommandTestCase {
            description: "a narrowing written before the group",
            command: &["build", "--select", "tag:daily,job_group:reports"],
            expected_grouping: Some(split_group(
                "reports",
                &[("nightly", &["build", "--select", "tag:daily,job:nightly"])],
            )),
        },
        GroupMemberCommandTestCase {
            description: "the bare group name",
            command: &["build", "--select", "reports"],
            expected_grouping: both(),
        },
        GroupMemberCommandTestCase {
            description: "a pattern matching one group",
            command: &["build", "--select", "job_group:rep*"],
            expected_grouping: both(),
        },
        GroupMemberCommandTestCase {
            description: "a pattern matching two groups is merged",
            command: &["build", "--select", "job_group:r*"],
            expected_grouping: Some(merged_groups(&["reports", "rollups"])),
        },
        GroupMemberCommandTestCase {
            description: "a group expanded with + is merged",
            command: &["build", "--select", "+job_group:reports"],
            expected_grouping: Some(merged_groups(&["reports"])),
        },
        GroupMemberCommandTestCase {
            description: "a group whose name a setting repeats is merged, not left unrefused",
            command: &["build", "--select", "7", "--concurrency", "7"],
            expected_grouping: Some(merged_groups(&["7"])),
        },
        GroupMemberCommandTestCase {
            description: "a job pattern matching a job and a group's name matches the job only",
            command: &["build", "--select", "job:[nr][ie]*"],
            expected_grouping: Some(named_jobs(&[(
                "nightly",
                &["build", "--select", "job:nightly"],
                &["model:order_totals", "model:orders"],
                &[],
                None,
            )])),
        },
        GroupMemberCommandTestCase {
            description: "a group beside another selector is merged",
            command: &["build", "--select", "job_group:reports", "customers"],
            expected_grouping: Some(merged_groups(&["reports"])),
        },
        GroupMemberCommandTestCase {
            description: "a job that is not a group runs as the one member of its build's group",
            command: &["build", "--select", "job:nightly"],
            expected_grouping: Some(named_jobs(&[(
                "nightly",
                &["build", "--select", "job:nightly"],
                &["model:order_totals", "model:orders"],
                &[],
                None,
            )])),
        },
        GroupMemberCommandTestCase {
            description: "a past-run filter leaves out each member it selects no node of",
            command: &[
                "build",
                "--select",
                "job_group:reports,failed:01a1d3b9,run:01a1d3b9",
            ],
            expected_grouping: Some(split_group(
                "reports",
                &[(
                    "weekly",
                    &[
                        "build",
                        "--select",
                        "job:weekly,failed:01a1d3b9,run:01a1d3b9",
                    ],
                )],
            )),
        },
        GroupMemberCommandTestCase {
            description: "a group to seed is not a build",
            command: &["seed", "--select", "job_group:reports"],
            expected_grouping: None,
        },
    ];
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        assert_eq!(
            publication
                .grouped_build(&command, &past)
                .expect("the command parses"),
            test_case.expected_grouping,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_build_naming_jobs_when_split_then_each_job_is_a_member_in_wait_order_building_its_own_nodes_once()
 {
    let keys =
        |keys: &[&str]| -> BTreeSet<String> { keys.iter().map(|key| (*key).to_owned()).collect() };
    let jobs = PublishedJobs {
        selections: BTreeMap::from([
            ("staging_job".to_owned(), keys(&["model:stg_orders"])),
            (
                "orders_job".to_owned(),
                keys(&["model:order_totals", "model:orders"]),
            ),
            ("totals_job".to_owned(), keys(&["model:order_totals"])),
            ("customers_job".to_owned(), keys(&["model:customers"])),
        ]),
        ..Default::default()
    };
    let publication = adhoc_planner().prepare(
        vec![
            resource("model:stg_orders", &[], &[], None),
            resource("model:orders", &["model:stg_orders"], &["daily"], None),
            resource("model:order_totals", &["model:orders"], &[], None),
            resource("model:customers", &[], &["daily"], None),
        ],
        jobs,
    );
    let test_cases = [
        NamedJobsTestCase {
            description: "a job runs after the job building what it reads, whatever the order typed",
            command: &["build", "--select", "job:orders_job", "job:staging_job"],
            expected_grouping: Some(named_jobs(&[
                (
                    "staging_job",
                    &["build", "--select", "job:staging_job"],
                    &["model:stg_orders"],
                    &[],
                    None,
                ),
                (
                    "orders_job",
                    &["build", "--select", "job:orders_job"],
                    &["model:order_totals", "model:orders"],
                    &["staging_job"],
                    None,
                ),
            ])),
        },
        NamedJobsTestCase {
            description: "a node two jobs select is built by the first, leaving a job with no node of its own out",
            command: &["build", "--select", "job:totals_job", "job:orders_job"],
            expected_grouping: Some(named_jobs(&[(
                "orders_job",
                &["build", "--select", "job:orders_job"],
                &["model:order_totals", "model:orders"],
                &[],
                None,
            )])),
        },
        NamedJobsTestCase {
            description: "a job narrowed after its name keeps the narrowing; independent jobs run as named",
            command: &[
                "build",
                "--select",
                "job:orders_job,tag:daily",
                "job:customers_job",
            ],
            expected_grouping: Some(named_jobs(&[
                (
                    "orders_job",
                    &["build", "--select", "job:orders_job,tag:daily"],
                    &["model:orders"],
                    &[],
                    Some((&["tag:daily"], &[])),
                ),
                (
                    "customers_job",
                    &["build", "--select", "job:customers_job"],
                    &["model:customers"],
                    &[],
                    None,
                ),
            ])),
        },
        NamedJobsTestCase {
            description: "an exclude narrows every job",
            command: &[
                "build",
                "--select",
                "job:orders_job",
                "--exclude",
                "order_totals",
            ],
            expected_grouping: Some(named_jobs(&[(
                "orders_job",
                &[
                    "build",
                    "--exclude",
                    "order_totals",
                    "--select",
                    "job:orders_job",
                ],
                &["model:orders"],
                &[],
                Some((&[], &["order_totals"])),
            )])),
        },
        NamedJobsTestCase {
            description: "a node selected beside the jobs keeps one ad hoc build",
            command: &["build", "--select", "job:orders_job", "customers"],
            expected_grouping: None,
        },
        NamedJobsTestCase {
            description: "a job named twice keeps one ad hoc build",
            command: &[
                "build",
                "--select",
                "job:orders_job,tag:daily",
                "job:orders_job",
            ],
            expected_grouping: None,
        },
    ];
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        assert_eq!(
            publication
                .grouped_build(&command, &PastRuns::new())
                .expect("the command parses"),
            test_case.expected_grouping,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_group_run_that_failed_audits_when_its_failures_rerun_then_each_singular_audit_reruns_in_the_members_that_ran_it()
 {
    const RERUN: &[&str] = &[
        "build",
        "--select",
        "job_group:reports,failed:01a1d3b9+,run:01a1d3b9",
    ];
    const FAILED_SINCE: &[&str] = &["build", "--select", "job_group:reports,failed:01a1d3b9+"];
    const RERUN_NIGHTLY: &str = "job:nightly,failed:01a1d3b9+,run:01a1d3b9";
    const RERUN_WEEKLY: &str = "job:weekly,failed:01a1d3b9+,run:01a1d3b9";
    const NO_RECORD: &str = "run 01a1d3b9 records no member of reports that ran audit:customers_have_orders, so a rerun of reports can't run it; rerun it on its own with 'Rerun the failed audit only', or leave it out with --exclude audit:customers_have_orders";
    const NO_LONGER_MEMBER: &str = "audit:customers_have_orders ran in retired_job, which is no longer in reports, so a rerun of reports can't run it; rerun it on its own with 'Rerun the failed audit only', or leave it out with --exclude audit:customers_have_orders";
    let test_cases = [
        GroupAuditRerunTestCase {
            description: "an audit reading both members' models reruns only in the member that ran it, which builds nothing else",
            command: RERUN,
            failed: &["audit:customers_have_orders"],
            ran_by: &[("audit:customers_have_orders", &["weekly"])],
            expected_grouping: Ok(split_group(
                "reports",
                &[(
                    "weekly",
                    &[
                        "build",
                        "--select",
                        RERUN_WEEKLY,
                        "--select",
                        "audit:customers_have_orders",
                    ],
                )],
            )),
        },
        GroupAuditRerunTestCase {
            description: "an audit both members ran reruns in each, beside a failed model",
            command: RERUN,
            failed: &["model:orders", "audit:customers_have_orders"],
            ran_by: &[("audit:customers_have_orders", &["nightly", "weekly"])],
            expected_grouping: Ok(split_group(
                "reports",
                &[
                    (
                        "nightly",
                        &[
                            "build",
                            "--select",
                            RERUN_NIGHTLY,
                            "--select",
                            "audit:customers_have_orders",
                        ],
                    ),
                    (
                        "weekly",
                        &[
                            "build",
                            "--select",
                            RERUN_WEEKLY,
                            "--select",
                            "audit:customers_have_orders",
                        ],
                    ),
                ],
            )),
        },
        GroupAuditRerunTestCase {
            description: "an attached audit is left to the model it failed, which the rerun selects",
            command: RERUN,
            failed: &["model:orders", "audit:not_null_orders_id"],
            ran_by: &[],
            expected_grouping: Ok(split_group(
                "reports",
                &[("nightly", &["build", "--select", RERUN_NIGHTLY])],
            )),
        },
        GroupAuditRerunTestCase {
            description: "a filter that leaves out the failed audit reruns it in no member, as the launch reads the filter",
            command: &[
                "build",
                "--select",
                "job_group:reports,failed:01a1d3b9,model:orders",
            ],
            failed: &["model:orders", "audit:customers_have_orders"],
            ran_by: &[("audit:customers_have_orders", &["weekly"])],
            expected_grouping: Ok(split_group(
                "reports",
                &[
                    (
                        "nightly",
                        &[
                            "build",
                            "--select",
                            "job:nightly,failed:01a1d3b9,model:orders",
                        ],
                    ),
                    (
                        "weekly",
                        &[
                            "build",
                            "--select",
                            "job:weekly,failed:01a1d3b9,model:orders",
                        ],
                    ),
                ],
            )),
        },
        GroupAuditRerunTestCase {
            description: "an audit the run records no member running is refused, with the ways out",
            command: FAILED_SINCE,
            failed: &["model:orders", "audit:customers_have_orders"],
            ran_by: &[],
            expected_grouping: Err(NO_RECORD),
        },
        GroupAuditRerunTestCase {
            description: "an audit that ran only in a job no longer in the group is refused, with the ways out",
            command: RERUN,
            failed: &["audit:customers_have_orders"],
            ran_by: &[("audit:customers_have_orders", &["retired_job"])],
            expected_grouping: Err(NO_LONGER_MEMBER),
        },
        GroupAuditRerunTestCase {
            description: "excluding the audit the rerun can't place reruns the rest",
            command: &[
                "build",
                "--select",
                "job_group:reports,failed:01a1d3b9+",
                "--exclude",
                "audit:customers_have_orders",
            ],
            failed: &["model:orders", "audit:customers_have_orders"],
            ran_by: &[],
            expected_grouping: Ok(split_group(
                "reports",
                &[(
                    "nightly",
                    &[
                        "build",
                        "--select",
                        "job:nightly,failed:01a1d3b9+",
                        "--exclude",
                        "audit:customers_have_orders",
                    ],
                )],
            )),
        },
    ];
    let publication = audited_reports_publication();
    for test_case in test_cases {
        let past = failed_reports_run(test_case.failed, test_case.ran_by);
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let actual = publication
            .grouped_build(&command, &past)
            .map(|grouping| grouping.expect("the rerun names one group"));
        assert_eq!(
            actual,
            test_case.expected_grouping.clone().map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}
