use std::collections::BTreeMap;

use serde_json::json;

use crate::job_settings::_helpers::build_job_settings::build_job_settings;
use crate::job_settings::_helpers::named_jobs::named_jobs;
use crate::job_settings::tests::helpers::{declared, frozen_vars_build, given_vars_build, strings};
use crate::job_settings::tests::test_types::{
    BuildJobSettingsTestCase, FrozenVarsTestCase, GivenVarsTestCase,
};

#[test]
fn given_named_jobs_when_merging_build_settings_then_they_must_agree() {
    let test_cases = [
        BuildJobSettingsTestCase {
            description: "a job that leaves vars unset differs from one that sets them",
            select: &["crm_job", "job:orders_job"],
            expected_named: vec!["crm_job", "orders_job"],
            expected_settings: Err(
                "jobs crm_job and orders_job set vars differently ({\"region\":\"eu\"} \
                 and not set); a build applies vars to everything it runs",
            ),
        },
        BuildJobSettingsTestCase {
            description: "a single job's vars",
            select: &["job:crm_job,customers"],
            expected_named: vec!["crm_job"],
            expected_settings: Ok(BTreeMap::from([("vars", json!({"region": "eu"}))])),
        },
        BuildJobSettingsTestCase {
            description: "two jobs with different vars",
            select: &["job:crm_job job:crm_us_job"],
            expected_named: vec!["crm_job", "crm_us_job"],
            expected_settings: Err(
                "jobs crm_job and crm_us_job set vars differently ({\"region\":\"eu\"} \
                 and {\"region\":\"us\"}); a build applies vars to everything it runs",
            ),
        },
        BuildJobSettingsTestCase {
            description: "a job: pattern names every job it matches",
            select: &["job:crm_*"],
            expected_named: vec!["crm_job", "crm_us_job"],
            expected_settings: Err(
                "jobs crm_job and crm_us_job set vars differently ({\"region\":\"eu\"} \
                 and {\"region\":\"us\"}); a build applies vars to everything it runs",
            ),
        },
        BuildJobSettingsTestCase {
            description: "jobs on different warehouses build together: warehouse is per node",
            select: &["job:orders_wh_job job:refunds_wh_job"],
            expected_named: vec!["orders_wh_job", "refunds_wh_job"],
            expected_settings: Ok(BTreeMap::new()),
        },
        BuildJobSettingsTestCase {
            description: "a group's jobs without build-wide settings",
            select: &["job_group:daily_group"],
            expected_named: vec!["orders_job", "refunds_job"],
            expected_settings: Ok(BTreeMap::new()),
        },
        BuildJobSettingsTestCase {
            description: "tags, paths and node names name no job",
            select: &["tag:daily sql/models/marts orders"],
            expected_named: vec![],
            expected_settings: Ok(BTreeMap::new()),
        },
    ];
    for test_case in test_cases {
        let named: Vec<String> = named_jobs(&strings(test_case.select), &declared());
        assert_eq!(named, test_case.expected_named, "{}", test_case.description);
        let merged = build_job_settings(&named, &declared());
        let merged = merged
            .map(|settings| settings.into_iter().collect::<BTreeMap<String, _>>())
            .map_err(|conflict| conflict.message);
        let expected = test_case
            .expected_settings
            .map(|settings| {
                settings
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect()
            })
            .map_err(str::to_owned);
        assert_eq!(merged, expected, "{}", test_case.description);
    }
}

#[test]
fn given_vars_on_the_command_line_when_resolving_named_jobs_then_each_variable_settles_only_itself()
{
    let test_cases = [
        GivenVarsTestCase {
            description: "a variable --vars gives leaves the job's others",
            named: &["a_job"],
            given_vars: json!({"amount": "3"}),
            expected_vars: Ok(Some(json!({"region": "north"}))),
        },
        GivenVarsTestCase {
            description: "jobs that differ only on a variable --vars gives build together",
            named: &["a_job", "b_job"],
            given_vars: json!({"amount": "3"}),
            expected_vars: Ok(Some(json!({"region": "north"}))),
        },
        GivenVarsTestCase {
            description: "jobs that differ on a variable --vars does not give still conflict",
            named: &["a_job", "c_job"],
            given_vars: json!({"amount": "3"}),
            expected_vars: Err(
                "jobs a_job and c_job set vars differently ({\"region\":\"north\"} and \
                 {\"region\":\"south\"}); a build applies vars to everything it runs",
            ),
        },
        GivenVarsTestCase {
            description: "--vars giving every variable the jobs set leaves them none",
            named: &["a_job", "c_job"],
            given_vars: json!({"amount": "3", "region": "east"}),
            expected_vars: Ok(None),
        },
        GivenVarsTestCase {
            description: "a job left no variables agrees with a job that sets none",
            named: &["a_job", "d_job"],
            given_vars: json!({"amount": "3", "region": "east"}),
            expected_vars: Ok(None),
        },
        GivenVarsTestCase {
            description: "a job --vars leaves no variables agrees with a job that sets vars = {}",
            named: &["a_job", "e_job"],
            given_vars: json!({"amount": "3", "region": "east"}),
            expected_vars: Ok(None),
        },
        GivenVarsTestCase {
            description: "--vars naming a variable no job sets keeps every job's",
            named: &["a_job"],
            given_vars: json!({"other": "1"}),
            expected_vars: Ok(Some(json!({"amount": "5", "region": "north"}))),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            given_vars_build(test_case.named, test_case.given_vars),
            test_case.expected_vars.map_err(str::to_owned),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_frozen_build_with_vars_when_applying_its_jobs_then_it_keeps_what_the_server_weighed() {
    let test_cases = [
        FrozenVarsTestCase {
            description: "frozen with the job's other variables, the build applies them",
            job_settings: json!({"vars": {"region": "north"}}),
            expected_vars: Some(json!({"region": "north"})),
        },
        FrozenVarsTestCase {
            description: "frozen before variables merged by name, the build applies none of the job's",
            job_settings: json!({}),
            expected_vars: None,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            frozen_vars_build(test_case.job_settings),
            Ok(test_case.expected_vars),
            "{}",
            test_case.description
        );
    }
}
