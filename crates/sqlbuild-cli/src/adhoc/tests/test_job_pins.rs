//! A build naming jobs pins each to the frozen nodes it gives settings to, as `sqb build` decides them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlbuild_orchestration::runs::models::{PastRunResults, PublishedJobs};
use sqlbuild_orchestration::runs::types::PastRuns;

use crate::adhoc::main::adhoc_planner::adhoc_planner;
use crate::adhoc::tests::helpers::{
    expected_pins, merged_groups, named_jobs, nightly_pin, resource, split_group, weekly_pin,
};
use crate::adhoc::tests::test_types::{
    FunctionPinTestCase, GroupMemberCommandTestCase, JobPinTestCase, NamedJobsTestCase,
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
                ("nightly", &["build", "job:nightly"]),
                ("weekly", &["build", "job:weekly"]),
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
            command: &["build", "job_group:reports"],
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
            command: &["build", "reports"],
            expected_grouping: both(),
        },
        GroupMemberCommandTestCase {
            description: "a pattern matching one group",
            command: &["build", "job_group:rep*"],
            expected_grouping: both(),
        },
        GroupMemberCommandTestCase {
            description: "a pattern matching two groups is merged",
            command: &["build", "job_group:r*"],
            expected_grouping: Some(merged_groups(&["reports", "rollups"])),
        },
        GroupMemberCommandTestCase {
            description: "a group expanded with + is merged",
            command: &["build", "+job_group:reports"],
            expected_grouping: Some(merged_groups(&["reports"])),
        },
        GroupMemberCommandTestCase {
            description: "a group whose name a setting repeats is merged, not left unrefused",
            command: &["build", "--select", "7", "--concurrency", "7"],
            expected_grouping: Some(merged_groups(&["7"])),
        },
        GroupMemberCommandTestCase {
            description: "a job pattern matching a job and a group's name matches the job only",
            command: &["build", "job:[nr][ie]*"],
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
            command: &["build", "job_group:reports,failed:01a1d3b9,run:01a1d3b9"],
            expected_grouping: Some(split_group(
                "reports",
                &[(
                    "weekly",
                    &["build", "job:weekly,failed:01a1d3b9,run:01a1d3b9"],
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
            command: &["build", "job:orders_job,tag:daily", "job:customers_job"],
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
