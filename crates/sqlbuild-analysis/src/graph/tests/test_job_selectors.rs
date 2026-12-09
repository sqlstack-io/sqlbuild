use crate::graph::tests::helpers::{
    failure, job_selection, job_selection_without_files, names, needs_jobs,
};
use crate::graph::tests::test_types::{
    JobSelectorErrorTestCase, JobSelectorTestCase, NeedsJobsTestCase,
};

#[test]
fn given_attached_jobs_when_resolving_then_jobs_select_their_own_nodes() {
    let test_cases = [
        JobSelectorTestCase {
            description: "a job selects its selection and the functions it needs",
            select: &["job:nightly"],
            exclude: &[],
            expected_names: &["orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a bare job name needs no prefix",
            select: &["nightly"],
            exclude: &[],
            expected_names: &["orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a job's own exclusion holds",
            select: &["job:marts_without_items"],
            exclude: &[],
            expected_names: &["customer_orders", "orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a job group selects the union of its jobs",
            select: &["job_group:daily_group"],
            exclude: &[],
            expected_names: &["customers", "orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a bare job group name needs no prefix",
            select: &["daily_group"],
            exclude: &[],
            expected_names: &["customers", "orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a published job group selects as one",
            select: &["job_group:published_group"],
            exclude: &[],
            expected_names: &["customers"],
        },
        JobSelectorTestCase {
            description: "a job group pattern matches job group names only",
            select: &["job_group:*a*"],
            exclude: &[],
            expected_names: &["customers", "orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a job intersects with other selectors",
            select: &["job:marts,tag:finance"],
            exclude: &[],
            expected_names: &["order_items", "tax"],
        },
        JobSelectorTestCase {
            description: "a command exclusion narrows a job",
            select: &["job:marts"],
            exclude: &["order_items"],
            expected_names: &["customer_orders", "orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a job can be excluded",
            select: &["job:marts"],
            exclude: &["job:nightly"],
            expected_names: &["customer_orders", "order_items", "tax"],
        },
        JobSelectorTestCase {
            description: "expansion applies to the job's nodes",
            select: &["+job:crm+"],
            exclude: &[],
            expected_names: &["customer_orders", "customers", "tax"],
        },
        JobSelectorTestCase {
            description: "a job pattern matches job names",
            select: &["job:cr?"],
            exclude: &[],
            expected_names: &["customers"],
        },
        JobSelectorTestCase {
            description: "a job folder selects what the jobs declared in it select",
            select: &["jobpath:customers/"],
            exclude: &[],
            expected_names: &["customers"],
        },
        JobSelectorTestCase {
            description: "a job folder takes its subfolders' jobs, and not a sibling folder sharing its name's start",
            select: &["jobpath:orders"],
            exclude: &[],
            expected_names: &["customer_orders", "order_items", "orders", "tax"],
        },
        JobSelectorTestCase {
            description: "a job folder intersects with other selectors",
            select: &["jobpath:orders/,tag:finance"],
            exclude: &[],
            expected_names: &["order_items", "tax"],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            job_selection(true, test_case.select, test_case.exclude),
            Ok(names(test_case.expected_names)),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_job_selectors_when_unresolvable_then_fails_with_message() {
    let test_cases = [
        JobSelectorErrorTestCase {
            description: "jobs not loaded",
            attached: false,
            select: &["job:nightly"],
            expected_error: (
                "S010",
                "selector 'job:nightly' selects a job; jobs cannot be selected here",
                None,
            ),
        },
        JobSelectorErrorTestCase {
            description: "unknown job suggests a job",
            attached: true,
            select: &["job:nightyl"],
            expected_error: (
                "S007",
                "unknown job name 'nightyl'",
                Some("did you mean 'nightly'?"),
            ),
        },
        JobSelectorErrorTestCase {
            description: "unknown bare name suggests a job",
            attached: true,
            select: &["nightyl"],
            expected_error: (
                "S007",
                "unknown selector name 'nightyl'",
                Some("did you mean 'nightly'?"),
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job's own selection failure surfaces",
            attached: true,
            select: &["job:broken"],
            expected_error: ("S007", "unknown selector name 'missing'", None),
        },
        JobSelectorErrorTestCase {
            description: "a job cannot select another job",
            attached: true,
            select: &["job:nested"],
            expected_error: (
                "S010",
                "selector 'job:nightly' selects a job; jobs cannot be selected here",
                None,
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job cannot end a path selector",
            attached: true,
            select: &["orders~nightly"],
            expected_error: (
                "S003",
                "path selector endpoint 'nightly' is a job; path selectors join two nodes",
                None,
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job: prefix cannot start a path selector",
            attached: false,
            select: &["job:nightly~orders"],
            expected_error: (
                "S003",
                "path selector endpoint 'job:nightly' is a job; path selectors join two nodes",
                None,
            ),
        },
        JobSelectorErrorTestCase {
            description: "job folders not loaded",
            attached: false,
            select: &["jobpath:orders/"],
            expected_error: (
                "S010",
                "selector 'jobpath:orders/' selects jobs; jobs cannot be selected here",
                None,
            ),
        },
        JobSelectorErrorTestCase {
            description: "a folder no job is declared in suggests one",
            attached: true,
            select: &["jobpath:ordrs/"],
            expected_error: (
                "S009",
                "no jobs declared under 'orchestration/jobs/ordrs'",
                Some("did you mean 'orders'?"),
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job group's folder holds no jobs",
            attached: true,
            select: &["jobpath:orchestration/job_groups/"],
            expected_error: (
                "S009",
                "no jobs declared under 'orchestration/jobs/orchestration/job_groups'",
                None,
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job in the folder whose own selection fails fails it",
            attached: true,
            select: &["jobpath:orders_archive/"],
            expected_error: ("S007", "unknown selector name 'missing'", None),
        },
        JobSelectorErrorTestCase {
            description: "a job prefix naming a job group names the job group prefix",
            attached: true,
            select: &["job:daily_group"],
            expected_error: (
                "S007",
                "'job:daily_group' names a job group, and job: selects jobs only",
                Some("select it with 'job_group:daily_group'"),
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job prefix naming a published job group names the job group prefix",
            attached: true,
            select: &["job:published_group"],
            expected_error: (
                "S007",
                "'job:published_group' names a job group, and job: selects jobs only",
                Some("select it with 'job_group:published_group'"),
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job group prefix naming a job names the job prefix",
            attached: true,
            select: &["job_group:nightly"],
            expected_error: (
                "S007",
                "'job_group:nightly' names a job, and job_group: selects job groups only",
                Some("select it with 'job:nightly'"),
            ),
        },
        JobSelectorErrorTestCase {
            description: "a job pattern matching only job groups matches nothing",
            attached: true,
            select: &["job:*_group"],
            expected_error: ("S007", "unknown job pattern '*_group'", None),
        },
        JobSelectorErrorTestCase {
            description: "a group with an unknown member",
            attached: true,
            select: &["job_group:ghost_group"],
            expected_error: (
                "S007",
                "job group 'ghost_group' names unknown job 'ghost'",
                None,
            ),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            job_selection(test_case.attached, test_case.select, &[]),
            Err(failure(test_case.expected_error)),
            "{}",
            test_case.description
        );
    }
    assert_eq!(
        job_selection_without_files(&["jobpath:orders/"]),
        Err(failure((
            "S010",
            "selector 'jobpath:orders/' selects jobs by the folder they are declared in, and the files jobs are declared in aren't known here",
            None,
        ))),
        "jobs whose files the catalog does not know"
    );
}

#[test]
fn given_selectors_when_scanning_then_only_job_references_need_jobs() {
    let test_cases = [
        NeedsJobsTestCase {
            description: "job prefix",
            selectors: &["job:nightly"],
            also_known: &[],
            expected_needs_jobs: true,
        },
        NeedsJobsTestCase {
            description: "graph name",
            selectors: &["+orders+"],
            also_known: &[],
            expected_needs_jobs: false,
        },
        NeedsJobsTestCase {
            description: "bare name outside the graph",
            selectors: &["nightly"],
            also_known: &[],
            expected_needs_jobs: true,
        },
        NeedsJobsTestCase {
            description: "job inside an intersection of a later token",
            selectors: &["orders", "tag:daily,job:nightly"],
            also_known: &[],
            expected_needs_jobs: true,
        },
        NeedsJobsTestCase {
            description: "job folder",
            selectors: &["jobpath:orders/"],
            also_known: &[],
            expected_needs_jobs: true,
        },
        NeedsJobsTestCase {
            description: "name another selector knows",
            selectors: &["load_orders"],
            also_known: &["load_orders"],
            expected_needs_jobs: false,
        },
        NeedsJobsTestCase {
            description: "patterns, paths and folders",
            selectors: &[
                "night*",
                "orders~nightly",
                "path:sql/models/mart",
                "tag:daily",
            ],
            also_known: &[],
            expected_needs_jobs: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            needs_jobs(test_case.selectors, test_case.also_known),
            test_case.expected_needs_jobs,
            "{}",
            test_case.description
        );
    }
}
