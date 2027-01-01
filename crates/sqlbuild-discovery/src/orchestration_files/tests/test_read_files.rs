use std::collections::BTreeMap;

use crate::orchestration_files::_helpers::read_job_file::read_job_file;
use crate::orchestration_files::models::{JanitorFile, JobWorkFile};
use crate::orchestration_files::tests::helpers::{at, group_members, written};
use crate::orchestration_files::tests::test_types::{
    FileErrorTestCase, GroupDependenciesTestCase, GroupReadTestCase, JobReadTestCase,
};
use dagnet_project::orchestration_files::main::read_group_file::read_group_file;
use dagnet_project::orchestration_files::models::{
    DependencyFailure, DependencySettings, InitialStatus, JobGroupDependencies, Overlap,
    Positioned, RetryPolicy, ScheduleFile, ScheduleSource, StartBy, WaitFor,
};

const JOB_KEYS_HELP: &str = "supported keys: clone, container_limits, description, exclude, janitor, \
     job_concurrency_limits, name, overlap, owner, retry, schedule, select, settings, targets";
const DEPENDENCY_GROUP: &str = "name = \"nightly_job_group\"\ndescription = \"d\"\njobs = [\"orders_job\", \"partner_export_job\"]\n\n";

const FULL_JOB: &str = r#"name = "orders_export_job"
description = "Write the daily partner file."
select = "python/nodes/orders/partner_export"
exclude = "tag:slow"
targets = ["production"]
owner = "Orders team"
overlap = "skip"
job_concurrency_limits = { warehouse = 2, supplier_api = 1 }
schedule = { calendar = "trading_days_calendar", timezone = "Europe/London", default_status = "paused" }

[retry]
attempts = 3

[container_limits]
memory = "2g"
cpus = 1.5

[settings]
vars = { batch = 23 }
concurrency = 4
"#;

#[test]
fn given_job_files_when_reading_then_types_every_field_and_keeps_positions() {
    let test_cases = [
        JobReadTestCase {
            description: "a job using every key",
            text: FULL_JOB,
            expected_name: written("orders_export_job", 1, 8),
            expected_work: JobWorkFile::Build,
            expected_select: Some(written("python/nodes/orders/partner_export", 3, 10)),
            expected_exclude: Some("tag:slow"),
            expected_overlap: Overlap::Skip,
            expected_job_concurrency_limits: &[("supplier_api", 1), ("warehouse", 2)],
            expected_retry: Some(RetryPolicy {
                attempts: 3,
                delay_seconds: 0,
            }),
            expected_schedule: Some(ScheduleFile {
                source: ScheduleSource::Calendar(written("trading_days_calendar", 9, 25)),
                timezone: written("Europe/London", 9, 61),
                starts_at: None,
                default_status: InitialStatus::Paused,
                lines: (9, 9),
            }),
            expected_cpus: Some(serde_json::json!(1.5)),
            expected_settings: BTreeMap::from([
                ("concurrency".to_owned(), serde_json::json!(4)),
                ("vars".to_owned(), serde_json::json!({"batch": 23})),
            ]),
        },
        JobReadTestCase {
            description: "a job with only the required keys takes the defaults",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nexclude = \" \"\n",
            expected_name: written("a_job", 1, 8),
            expected_work: JobWorkFile::Build,
            expected_select: Some(written("orders", 3, 10)),
            expected_exclude: None,
            expected_overlap: Overlap::Queue,
            expected_job_concurrency_limits: &[],
            expected_retry: None,
            expected_schedule: None,
            expected_cpus: None,
            expected_settings: BTreeMap::new(),
        },
        JobReadTestCase {
            description: "a job with a retry table uses the current names",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\n\n[retry]\nattempts = 3\ndelay_seconds = 900\n",
            expected_name: written("a_job", 1, 8),
            expected_work: JobWorkFile::Build,
            expected_select: Some(written("orders", 3, 10)),
            expected_exclude: None,
            expected_overlap: Overlap::Queue,
            expected_job_concurrency_limits: &[],
            expected_retry: Some(RetryPolicy {
                attempts: 3,
                delay_seconds: 900,
            }),
            expected_schedule: None,
            expected_cpus: None,
            expected_settings: BTreeMap::new(),
        },
        JobReadTestCase {
            description: "a schedule table is written from its header through its last key, spanned or not",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\n\n[schedule]\ncron = \"0 5 * * *\"\ntimezone = \"UTC\"\ndefault_status = \"paused\"\n\n[retry]\nattempts = 3\n",
            expected_name: written("a_job", 1, 8),
            expected_work: JobWorkFile::Build,
            expected_select: Some(written("orders", 3, 10)),
            expected_exclude: None,
            expected_overlap: Overlap::Queue,
            expected_job_concurrency_limits: &[],
            expected_retry: Some(RetryPolicy {
                attempts: 3,
                delay_seconds: 0,
            }),
            expected_schedule: Some(ScheduleFile {
                source: ScheduleSource::Cron(written("0 5 * * *", 6, 8)),
                timezone: written("UTC", 7, 12),
                starts_at: None,
                default_status: InitialStatus::Paused,
                lines: (5, 8),
            }),
            expected_cpus: None,
            expected_settings: BTreeMap::new(),
        },
        JobReadTestCase {
            description: "a clone job keeps its selection and names the target it copies from",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"tag:daily\"\n\n[clone]\nfrom = \"production\"\nhard_copy = true\nconcurrency = 4\n",
            expected_name: written("a_job", 1, 8),
            expected_work: JobWorkFile::Clone {
                from: written("production", 6, 8),
                hard_copy: true,
                concurrency: Some(4),
            },
            expected_select: Some(written("tag:daily", 3, 10)),
            expected_exclude: None,
            expected_overlap: Overlap::Queue,
            expected_job_concurrency_limits: &[],
            expected_retry: None,
            expected_schedule: None,
            expected_cpus: None,
            expected_settings: BTreeMap::new(),
        },
        JobReadTestCase {
            description: "a janitor job has no selection and keeps only the values it sets",
            text: "name = \"a_job\"\ndescription = \"d\"\njanitor = { retention_days = 0, keep_in_use = true }\n",
            expected_name: written("a_job", 1, 8),
            expected_work: JobWorkFile::Janitor(JanitorFile {
                retention_days: Some(0),
                direct_state_history_versions: None,
                keep_in_use: Some(true),
            }),
            expected_select: None,
            expected_exclude: None,
            expected_overlap: Overlap::Queue,
            expected_job_concurrency_limits: &[],
            expected_retry: None,
            expected_schedule: None,
            expected_cpus: None,
            expected_settings: BTreeMap::new(),
        },
    ];
    for test_case in test_cases {
        let job = read_job_file(test_case.text).expect(test_case.description);
        assert_eq!(
            job.work, test_case.expected_work,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.run.name, test_case.expected_name,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.select, test_case.expected_select,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.exclude.map(|exclude| exclude.value).as_deref(),
            test_case.expected_exclude,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.run.overlap, test_case.expected_overlap,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.run
                .job_concurrency_limits
                .iter()
                .map(|(job_concurrency_limit, amount)| (job_concurrency_limit.as_str(), *amount))
                .collect::<Vec<_>>(),
            test_case.expected_job_concurrency_limits,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.run.retry, test_case.expected_retry,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.run.schedule, test_case.expected_schedule,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.resources
                .and_then(|resources| resources.value.get("cpus").cloned()),
            test_case.expected_cpus,
            "{}",
            test_case.description
        );
        assert_eq!(
            job.settings, test_case.expected_settings,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_invalid_job_files_when_reading_then_reports_message_position_and_help() {
    let test_cases = [
        FileErrorTestCase {
            description: "misspelt key",
            text: "name = \"a_job\"\ndescription = \"d\"\nselct = \"orders\"\n",
            expected_message: "unknown job key 'selct'",
            expected_position: at(3, 1),
            expected_help: Some("did you mean 'select'?"),
        },
        FileErrorTestCase {
            description: "top-level concurrency gets the generic help",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nconcurrency = 2\n",
            expected_message: "unknown job key 'concurrency'",
            expected_position: at(4, 1),
            expected_help: Some(JOB_KEYS_HELP),
        },
        FileErrorTestCase {
            description: "the retired on_failure table gets the generic help",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\n\n[on_failure]\nretries = 2\n",
            expected_message: "unknown job key 'on_failure'",
            expected_position: at(5, 2),
            expected_help: Some(JOB_KEYS_HELP),
        },
        FileErrorTestCase {
            description: "the renamed resources table gets the generic help",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\n\n[resources]\ncpus = 1\n",
            expected_message: "unknown job key 'resources'",
            expected_position: at(5, 2),
            expected_help: Some(JOB_KEYS_HELP),
        },
        FileErrorTestCase {
            description: "a job concurrency limit amount of zero",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\njob_concurrency_limits = { supplier_api = 0 }\n",
            expected_message: "job_concurrency_limits.supplier_api must take a whole number of slots from 1 to 10000, such as supplier_api = 1",
            expected_position: at(4, 43),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a job concurrency limit written as a list",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\njob_concurrency_limits = [\"supplier_api\"]\n",
            expected_message: "invalid type: sequence, expected a map",
            expected_position: at(4, 26),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "blank select",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"  \"\n",
            expected_message: "select must not be blank",
            expected_position: at(3, 10),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "both cron and calendar",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nschedule = { cron = \"0 2 * * *\", calendar = \"c_calendar\", timezone = \"UTC\" }\n",
            expected_message: "schedule needs exactly one of `cron` or `calendar`",
            expected_position: at(4, 12),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "retry delay beyond a day",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nretry = { attempts = 2, delay_seconds = 86401 }\n",
            expected_message: "retry delay_seconds must be a whole number from 0 to 86400",
            expected_position: at(4, 41),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "attempts out of range",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\n[retry]\nattempts = 12\n",
            expected_message: "retry attempts must be a whole number from 2 to 11",
            expected_position: at(5, 12),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a single attempt never retries",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\n[retry]\nattempts = 1\n",
            expected_message: "retry attempts must be a whole number from 2 to 11",
            expected_position: at(5, 12),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "retry without attempts",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nretry = { delay_seconds = 60 }\n",
            expected_message: "retry needs `attempts`",
            expected_position: at(4, 9),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "the removed retry key names fail",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nretry = { retries = 2 }\n",
            expected_message: "unknown field `retries`, expected `attempts` or `delay_seconds`",
            expected_position: at(4, 11),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "unknown retry key",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nretry = { attempts = 1, delay = 5 }\n",
            expected_message: "unknown field `delay`, expected `attempts` or `delay_seconds`",
            expected_position: at(4, 25),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a build job without select",
            text: "name = \"a_job\"\ndescription = \"d\"\n",
            expected_message: "missing field `select`",
            expected_position: at(1, 1),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a clone job without select",
            text: "name = \"a_job\"\ndescription = \"d\"\nclone = { from = \"production\" }\n",
            expected_message: "missing field `select`",
            expected_position: at(1, 1),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a clone job without an origin",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nclone = { hard_copy = true }\n",
            expected_message: "missing field `from`",
            expected_position: at(4, 9),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a job that is both a clone and a janitor",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nclone = { from = \"production\" }\njanitor = {}\n",
            expected_message: "a job is a build, a [clone] or a [janitor] job, not both",
            expected_position: at(5, 11),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a janitor job that excludes nodes",
            text: "name = \"a_job\"\ndescription = \"d\"\nexclude = \"orders\"\njanitor = {}\n",
            expected_message: "a janitor job cleans up its whole target",
            expected_position: at(3, 11),
            expected_help: Some("remove `exclude`; a [janitor] job has no selection"),
        },
        FileErrorTestCase {
            description: "a janitor job that retries",
            text: "name = \"a_job\"\ndescription = \"d\"\nretry = { attempts = 2 }\njanitor = {}\n",
            expected_message: "a janitor job has no nodes to retry",
            expected_position: at(3, 9),
            expected_help: Some("remove [retry]; a failed janitor run is rerun as a whole"),
        },
        FileErrorTestCase {
            description: "a janitor job that turns keep_in_use off",
            text: "name = \"a_job\"\ndescription = \"d\"\n[janitor]\nkeep_in_use = false\n",
            expected_message: "janitor.keep_in_use can only be true",
            expected_position: at(4, 15),
            expected_help: Some("omit it to use the project's setting"),
        },
        FileErrorTestCase {
            description: "a negative janitor retention",
            text: "name = \"a_job\"\ndescription = \"d\"\n[janitor]\nretention_days = -1\n",
            expected_message: "janitor.retention_days must be a whole number of 0 or more",
            expected_position: at(4, 18),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a clone concurrency of 0",
            text: "name = \"a_job\"\ndescription = \"d\"\n[clone]\nfrom = \"production\"\nconcurrency = 0\n",
            expected_message: "clone.concurrency must be a whole number of 1 or more",
            expected_position: at(5, 15),
            expected_help: None,
        },
        FileErrorTestCase {
            description: "a clone job with build settings",
            text: "name = \"a_job\"\ndescription = \"d\"\nselect = \"orders\"\nclone = { from = \"production\" }\n[settings]\nfull_refresh = true\n",
            expected_message: "only a build job takes [settings]",
            expected_position: at(6, 16),
            expected_help: Some("remove [settings]; they are `sqb build` flags"),
        },
        FileErrorTestCase {
            description: "missing description",
            text: "name = \"a_job\"\nselect = \"orders\"\n",
            expected_message: "missing field `description`",
            expected_position: at(1, 1),
            expected_help: None,
        },
    ];
    for test_case in test_cases {
        let error = read_job_file(test_case.text).expect_err(test_case.description);
        assert_eq!(
            error.message, test_case.expected_message,
            "{}",
            test_case.description
        );
        assert_eq!(
            error.position, test_case.expected_position,
            "{}",
            test_case.description
        );
        assert_eq!(
            error.help.as_deref(),
            test_case.expected_help,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_group_files_when_reading_then_keeps_member_positions_and_refuses_repeats() {
    let test_cases = [
        GroupReadTestCase {
            description: "members keep their positions",
            text: "name = \"nightly_job_group\"\ndescription = \"d\"\njobs = [\"export_job\", \"carrier_job\"]\n",
            expected_members: Ok(vec![
                ("export_job".to_owned(), at(3, 9)),
                ("carrier_job".to_owned(), at(3, 23)),
            ]),
        },
        GroupReadTestCase {
            description: "a repeated member is refused at the repeat",
            text: "name = \"nightly_job_group\"\ndescription = \"d\"\njobs = [\"export_job\", \"export_job\"]\n",
            expected_members: Err(("job 'export_job' is listed twice".to_owned(), at(3, 23))),
        },
        GroupReadTestCase {
            description: "groups do not select",
            text: "name = \"nightly_job_group\"\ndescription = \"d\"\njobs = [\"export_job\"]\nselect = \"orders\"\n",
            expected_members: Err(("unknown job group key 'select'".to_owned(), at(4, 1))),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            group_members(test_case.text),
            test_case.expected_members,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_group_dependencies_when_reading_then_types_defaults_and_member_overrides() {
    let test_cases = [
        GroupDependenciesTestCase {
            description: "no dependencies table keeps today's behaviour",
            dependencies: "",
            expected_dependencies: Ok(JobGroupDependencies::default()),
        },
        GroupDependenciesTestCase {
            description: "defaults and a member override",
            dependencies: "[dependencies]\nwait_for = \"job\"\non_failure = \"run\"\n\n[dependencies.partner_export_job]\non_failure = \"skip\"\n",
            expected_dependencies: Ok(JobGroupDependencies {
                defaults: DependencySettings {
                    wait_for: Some(WaitFor::Job),
                    on_failure: Some(DependencyFailure::Run),
                    start_by: None,
                    not_before: None,
                    exclude: Vec::new(),
                },
                members: [(
                    "partner_export_job".to_owned(),
                    DependencySettings {
                        wait_for: None,
                        on_failure: Some(DependencyFailure::Skip),
                        start_by: None,
                        not_before: None,
                        exclude: Vec::new(),
                    },
                )]
                .into(),
            }),
        },
        GroupDependenciesTestCase {
            description: "partial is the explicit default",
            dependencies: "dependencies = { on_failure = \"partial\" }\n",
            expected_dependencies: Ok(JobGroupDependencies {
                defaults: DependencySettings {
                    wait_for: None,
                    on_failure: Some(DependencyFailure::Partial),
                    start_by: None,
                    not_before: None,
                    exclude: Vec::new(),
                },
                members: [].into(),
            }),
        },
        GroupDependenciesTestCase {
            description: "an override must name a member",
            dependencies: "[dependencies.inventory_job]\non_failure = \"skip\"\n",
            expected_dependencies: Err((
                "dependencies.inventory_job is neither `wait_for`, `on_failure` nor a job in `jobs`",
                at(5, 15),
            )),
        },
        GroupDependenciesTestCase {
            description: "an unknown failure policy",
            dependencies: "[dependencies]\non_failure = \"retry\"\n",
            expected_dependencies: Err((
                "on_failure must be one of \"partial\", \"skip\", \"run\"",
                at(6, 14),
            )),
        },
        GroupDependenciesTestCase {
            description: "an unknown override key",
            dependencies: "[dependencies.orders_job]\nretries = 2\n",
            expected_dependencies: Err((
                "unknown dependencies.orders_job key 'retries'; expected `wait_for`, `on_failure`, `start_by` or `not_before`",
                at(6, 1),
            )),
        },
        GroupDependenciesTestCase {
            description: "a member that runs regardless starts by a time of day in the schedule's zone",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = \"6:05\"\n",
            expected_dependencies: Ok(JobGroupDependencies {
                defaults: DependencySettings::default(),
                members: [(
                    "orders_job".to_owned(),
                    DependencySettings {
                        wait_for: None,
                        on_failure: Some(DependencyFailure::Run),
                        start_by: Some(Positioned {
                            value: StartBy {
                                hour: 6,
                                minute: 5,
                                timezone: None,
                            },
                            position: at(7, 12),
                        }),
                        not_before: None,
                        exclude: Vec::new(),
                    },
                )]
                .into(),
            }),
        },
        GroupDependenciesTestCase {
            description: "start_by names its zone and takes the group's run policy written after it",
            dependencies: "[dependencies.orders_job]\nstart_by = \"23:59 Europe/London\"\n\n[dependencies]\non_failure = \"run\"\n",
            expected_dependencies: Ok(JobGroupDependencies {
                defaults: DependencySettings {
                    wait_for: None,
                    on_failure: Some(DependencyFailure::Run),
                    start_by: None,
                    not_before: None,
                    exclude: Vec::new(),
                },
                members: [(
                    "orders_job".to_owned(),
                    DependencySettings {
                        start_by: Some(Positioned {
                            value: StartBy {
                                hour: 23,
                                minute: 59,
                                timezone: Some("Europe/London".to_owned()),
                            },
                            position: at(6, 12),
                        }),
                        not_before: None,
                        exclude: Vec::new(),
                        ..DependencySettings::default()
                    },
                )]
                .into(),
            }),
        },
        GroupDependenciesTestCase {
            description: "start_by under another failure policy names the member",
            dependencies: "[dependencies.orders_job]\nstart_by = \"06:00\"\n",
            expected_dependencies: Err((
                "dependencies.orders_job.start_by needs on_failure = \"run\", as orders_job may start before the jobs it depends on end",
                at(6, 1),
            )),
        },
        GroupDependenciesTestCase {
            description: "a duration is refused, as only clock times are supported",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = \"3h\"\n",
            expected_dependencies: Err((
                "start_by must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(7, 12),
            )),
        },
        GroupDependenciesTestCase {
            description: "a word is no time of day",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = \"soon\"\n",
            expected_dependencies: Err((
                "start_by must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(7, 12),
            )),
        },
        GroupDependenciesTestCase {
            description: "an hour past 23",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = \"24:00\"\n",
            expected_dependencies: Err((
                "start_by must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(7, 12),
            )),
        },
        GroupDependenciesTestCase {
            description: "a minute past 59",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = \"06:60\"\n",
            expected_dependencies: Err((
                "start_by must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(7, 12),
            )),
        },
        GroupDependenciesTestCase {
            description: "a minute needs two digits",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = \"06:5\"\n",
            expected_dependencies: Err((
                "start_by must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(7, 12),
            )),
        },
        GroupDependenciesTestCase {
            description: "seconds are not taken",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = \"06:00:00\"\n",
            expected_dependencies: Err((
                "start_by must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(7, 12),
            )),
        },
        GroupDependenciesTestCase {
            description: "a number is no time of day",
            dependencies: "[dependencies.orders_job]\non_failure = \"run\"\nstart_by = 360\n",
            expected_dependencies: Err((
                "start_by must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(7, 12),
            )),
        },
        GroupDependenciesTestCase {
            description: "not_before takes a time of day and its zone under any failure policy",
            dependencies: "[dependencies.orders_job]\nnot_before = \"23:00 America/New_York\"\n",
            expected_dependencies: Ok(JobGroupDependencies {
                defaults: DependencySettings::default(),
                members: [(
                    "orders_job".to_owned(),
                    DependencySettings {
                        not_before: Some(Positioned {
                            value: StartBy {
                                hour: 23,
                                minute: 0,
                                timezone: Some("America/New_York".to_owned()),
                            },
                            position: at(6, 14),
                        }),
                        ..DependencySettings::default()
                    },
                )]
                .into(),
            }),
        },
        GroupDependenciesTestCase {
            description: "not_before is a clock time, not a duration",
            dependencies: "[dependencies.orders_job]\nnot_before = \"2h\"\n",
            expected_dependencies: Err((
                "not_before must be a time of day, such as \"06:00\" or \"06:00 Europe/London\"; only clock times are supported",
                at(6, 14),
            )),
        },
        GroupDependenciesTestCase {
            description: "a member reads another member's last output without waiting for it",
            dependencies: "[dependencies.orders_job]\nwait_for = { exclude = [\"partner_export_job\"] }\n",
            expected_dependencies: Ok(JobGroupDependencies {
                defaults: DependencySettings::default(),
                members: [(
                    "orders_job".to_owned(),
                    DependencySettings {
                        wait_for: Some(WaitFor::Job),
                        exclude: vec![Positioned {
                            value: "partner_export_job".to_owned(),
                            position: at(6, 25),
                        }],
                        ..DependencySettings::default()
                    },
                )]
                .into(),
            }),
        },
        GroupDependenciesTestCase {
            description: "a member can't exclude itself",
            dependencies: "[dependencies.orders_job]\nwait_for = { exclude = [\"orders_job\"] }\n",
            expected_dependencies: Err((
                "dependencies.orders_job.wait_for.exclude: orders_job can't exclude itself",
                at(6, 25),
            )),
        },
        GroupDependenciesTestCase {
            description: "an excluded job must be a member",
            dependencies: "[dependencies.orders_job]\nwait_for = { exclude = [\"inventory_job\"] }\n",
            expected_dependencies: Err((
                "dependencies.orders_job.wait_for.exclude: inventory_job is not a job in `jobs`",
                at(6, 25),
            )),
        },
        GroupDependenciesTestCase {
            description: "waiting node by node is not available yet",
            dependencies: "[dependencies]\nwait_for = \"node\"\n",
            expected_dependencies: Err((
                "wait_for = \"node\" is not supported yet; it is planned, so use \"job\" for now",
                at(6, 12),
            )),
        },
    ];
    for test_case in test_cases {
        let text = format!("{DEPENDENCY_GROUP}{}", test_case.dependencies);
        assert_eq!(
            read_group_file(&text)
                .map(|group| group.dependencies)
                .map_err(|error| (error.message, error.position)),
            test_case
                .expected_dependencies
                .map_err(|(message, position)| (message.to_owned(), position)),
            "{}",
            test_case.description
        );
    }
}
