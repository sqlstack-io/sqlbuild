//! A build naming jobs pins each to the frozen nodes it gives settings to, as `sqb build` decides them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlbuild_orchestration::runs::models::PublishedJobs;
use sqlbuild_orchestration::runs::types::PastRuns;

use crate::adhoc::main::adhoc_planner::adhoc_planner;
use crate::adhoc::tests::helpers::{expected_pins, nightly_pin, resource, weekly_pin};
use crate::adhoc::tests::test_types::{
    FunctionPinTestCase, GroupMemberCommandTestCase, JobPinTestCase, SplitCommands,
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
            command: &["build", "--select", "job:reports"],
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
fn given_a_build_of_one_group_when_split_then_each_member_that_selects_a_node_gets_the_command_naming_it()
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
        ]),
        groups: BTreeMap::from([(
            "reports".to_owned(),
            vec!["nightly".to_owned(), "weekly".to_owned()],
        )]),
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
    let test_cases = [
        GroupMemberCommandTestCase {
            description: "a group by --select keeps the other flags",
            command: &["build", "--select", "job:reports", "--full-refresh"],
            expected_commands: Some((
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
            command: &["build", "job:reports"],
            expected_commands: Some((
                "reports",
                &[
                    ("nightly", &["build", "job:nightly"]),
                    ("weekly", &["build", "job:weekly"]),
                ],
            )),
        },
        GroupMemberCommandTestCase {
            description: "a narrowed group leaves out a member the narrowing empties",
            command: &["build", "--select", "job:reports,tag:daily"],
            expected_commands: Some((
                "reports",
                &[("nightly", &["build", "--select", "job:nightly,tag:daily"])],
            )),
        },
        GroupMemberCommandTestCase {
            description: "a job that is not a group",
            command: &["build", "--select", "job:nightly"],
            expected_commands: None,
        },
        GroupMemberCommandTestCase {
            description: "a group beside another selector is one build",
            command: &["build", "--select", "job:reports", "model:customers"],
            expected_commands: None,
        },
        GroupMemberCommandTestCase {
            description: "a group to seed is not a build",
            command: &["seed", "--select", "job:reports"],
            expected_commands: None,
        },
    ];
    for test_case in test_cases {
        let command: Vec<String> = test_case
            .command
            .iter()
            .map(|token| (*token).to_owned())
            .collect();
        let split = publication
            .group_member_commands(&command)
            .expect("the command parses");
        let actual: SplitCommands<'_> = split.as_ref().map(|(group, members)| {
            let members = members
                .iter()
                .map(|(member, argv)| (member.as_str(), argv.iter().map(String::as_str).collect()))
                .collect();
            (group.as_str(), members)
        });
        assert_eq!(
            actual,
            test_case.expected_commands.map(|(group, members)| {
                let members = members
                    .iter()
                    .map(|(member, argv)| (*member, argv.to_vec()));
                (group, members.collect())
            }),
            "{}",
            test_case.description
        );
    }
}
