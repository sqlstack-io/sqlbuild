use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlbuild_orchestration::platform::constants::PLAN_DOCUMENT_BYTES;
use sqlbuild_orchestration::runs::models::{PinnedJob, RunCommand};

use std::sync::Mutex;

use chrono::TimeDelta;

use crate::native_commands::_helpers::location::group_plan::group_step;
use crate::native_commands::_helpers::location::plan_document::plan_document;
use crate::native_commands::_helpers::location::plan_request::{
    plan_arguments, plans_changes, run_group_plan, run_plan, selected_names,
};
use crate::native_commands::_helpers::location::plan_reuse::{remember_plan, reused_plan};
use crate::native_commands::_helpers::location::work::next_work_check;
use crate::native_commands::constants::LOCATION_WORK_IDLE_POLL;
use crate::native_commands::constants::PLAN_NOT_PRODUCED;
use crate::native_commands::constants::{REUSED_PLAN_BYTES, REUSED_PLANS};
use crate::native_commands::models::LocationServe;
use crate::native_commands::models::LocationWorkTurn;
use crate::native_commands::models::PlanReuse;
use crate::native_commands::models::{PlanKey, PlanToKeep};
#[cfg(unix)]
use crate::native_commands::tests::helpers::through_scripted_runtime;
use crate::native_commands::tests::helpers::{
    concurrent_copy_reads, copies_read_by_slots, pinned_when_unchanged,
};
use crate::native_commands::tests::helpers::{
    contended_group, lent_slots, planned_across, runtimes_after_the_hold,
};
use crate::native_commands::tests::helpers::{
    finished_plan, finished_plan_bytes, kept_plans, plan_output, plan_to_keep, reuse_clock,
    reuse_key,
};
use crate::native_commands::tests::helpers::{idle_slot_polls, slot_outcome_after_waiting};
use crate::native_commands::tests::test_types::{
    ConcurrentCopyTestCase, CopiesReadTestCase, UnchangedCopyTestCase,
};
use crate::native_commands::tests::test_types::{
    ContendedGroupTestCase, HeldRuntimesTestCase, LendOrderTestCase, MemberStepsTestCase,
    SplitGroupPlanTestCase,
};
use crate::native_commands::tests::test_types::{
    GroupReplyTestCase, IdleSlotPollsTestCase, SlotWaitTestCase,
};
use crate::native_commands::tests::test_types::{
    GroupStepsTestCase, PinnedReuseTestCase, PlanChangesTestCase, PlanStepsTestCase,
    SelectionReuseTestCase,
};
use crate::native_commands::tests::test_types::{
    PlanArgumentsTestCase, PlanDocumentTestCase, PlanReuseBoundTestCase, PlanReuseTestCase,
    SelectedNamesTestCase, WorkCheckTestCase,
};

#[test]
fn given_plan_output_when_reading_it_on_a_location_then_diffs_always_travel_beside_the_document() {
    let test_cases = [
        PlanDocumentTestCase {
            description: "a small plan's diffs leave the document with their counts too",
            output: plan_output("+SELECT 2", 2),
            planned: true,
            expected_first_model: json!({"name": "model_0", "reason": "query_changed", "diff_stats": {
                "query": {"added": 1, "removed": 0, "whitespace_only": false},
                "config": {"added": 1, "removed": 0, "whitespace_only": false},
            }}),
            expected_diffs: (2, Some(vec!["+SELECT 2".to_owned()])),
        },
        PlanDocumentTestCase {
            description: "a plan over the document cap keeps every diff beside it",
            output: plan_output(
                &format!("+{}", "x".repeat(1024)),
                PLAN_DOCUMENT_BYTES / 1024 + 1,
            ),
            planned: true,
            expected_first_model: json!({"name": "model_0", "reason": "query_changed", "diff_stats": {
                "query": {"added": 1, "removed": 0, "whitespace_only": false},
                "config": {"added": 1, "removed": 0, "whitespace_only": false},
            }}),
            expected_diffs: (
                PLAN_DOCUMENT_BYTES / 1024 + 1,
                Some(vec![format!("+{}", "x".repeat(1024))]),
            ),
        },
        PlanDocumentTestCase {
            description: "a failed sqb plan is not read as a plan",
            output: plan_output("+SELECT 2", 1),
            planned: false,
            expected_first_model: Value::Null,
            expected_diffs: (0, None),
        },
    ];
    for test_case in test_cases {
        let (document, diffs) = plan_document(&test_case.output, test_case.planned);
        assert_eq!(
            (
                document["models"][0].clone(),
                diffs.len(),
                diffs
                    .get("model_0")
                    .and_then(|diff| diff.query_diff.clone()),
            ),
            (
                test_case.expected_first_model,
                test_case.expected_diffs.0,
                test_case.expected_diffs.1
            ),
            "{description}",
            description = test_case.description
        );
    }
}

#[test]
fn given_a_turn_of_location_work_when_scheduling_the_next_check_then_only_an_idle_turn_waits() {
    let test_cases = [
        WorkCheckTestCase {
            description: "a finished plan checks at once, as a person often plans again",
            claimed: true,
            sync: false,
            expected_wait: std::time::Duration::ZERO,
        },
        WorkCheckTestCase {
            description: "a requested sync checks at once too",
            claimed: true,
            sync: true,
            expected_wait: std::time::Duration::ZERO,
        },
        WorkCheckTestCase {
            description: "nothing to claim waits the idle interval",
            claimed: false,
            sync: false,
            expected_wait: LOCATION_WORK_IDLE_POLL,
        },
    ];
    let now = tokio::time::Instant::now();
    for test_case in test_cases {
        let turn = LocationWorkTurn {
            files: Vec::new(),
            sync: test_case.sync,
            claimed: test_case.claimed,
            republish: None,
        };
        assert_eq!(
            next_work_check(&turn, now) - now,
            test_case.expected_wait,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_kept_plan_when_the_same_request_comes_again_then_only_the_same_generation_copy_and_request_reuse_it_for_ten_minutes()
 {
    let reused_timings = json!({"planned_from": "synced_state", "reused_from": "2026-01-02T03:04:05Z",
        "total_seconds": 4.2, "steps": [{"name": "Detecting changes", "seconds": 4.2}]});
    let test_cases = [
        PlanReuseTestCase {
            description: "the same generation, copy and request reuse the plan and say when it was made",
            kept: (3, "copy-1", false),
            asked: (3, "copy-1", &["orders"]),
            age: TimeDelta::seconds(599),
            expected_timings: Some(reused_timings),
        },
        PlanReuseTestCase {
            description: "a plan ten minutes old is not reused, so windows and expiry follow the clock",
            kept: (3, "copy-1", false),
            asked: (3, "copy-1", &["orders"]),
            age: TimeDelta::minutes(10),
            expected_timings: None,
        },
        PlanReuseTestCase {
            description: "a newer synced copy plans again",
            kept: (3, "copy-1", false),
            asked: (3, "copy-2", &["orders"]),
            age: TimeDelta::zero(),
            expected_timings: None,
        },
        PlanReuseTestCase {
            description: "a newer generation plans again",
            kept: (3, "copy-1", false),
            asked: (4, "copy-1", &["orders"]),
            age: TimeDelta::zero(),
            expected_timings: None,
        },
        PlanReuseTestCase {
            description: "another selection plans again",
            kept: (3, "copy-1", false),
            asked: (3, "copy-1", &["customers"]),
            age: TimeDelta::zero(),
            expected_timings: None,
        },
        PlanReuseTestCase {
            description: "a failed plan is not kept",
            kept: (3, "copy-1", true),
            asked: (3, "copy-1", &["orders"]),
            age: TimeDelta::zero(),
            expected_timings: None,
        },
    ];
    for test_case in test_cases {
        let reuse: Mutex<Option<PlanReuse>> = Mutex::new(None);
        let (generation, version, failed) = test_case.kept;
        let (document, diffs) = finished_plan(failed);
        remember_plan(
            (&reuse, (REUSED_PLANS, REUSED_PLAN_BYTES)),
            plan_to_keep(generation, version, &["orders"]),
            (&document, &diffs),
        );
        let (generation, version, select) = test_case.asked;
        let reused = reused_plan(
            &reuse,
            (generation, version),
            &reuse_key(select),
            reuse_clock() + test_case.age,
        );
        assert_eq!(
            reused.map(|(document, _)| document["timings"].clone()),
            test_case.expected_timings,
            "{description}",
            description = test_case.description
        );
    }
}

#[test]
fn given_a_kept_plan_when_a_request_freezes_other_sinks_behind_the_same_names_then_it_plans_again()
{
    let keys =
        |keys: &[&str]| -> BTreeSet<String> { keys.iter().map(|key| (*key).to_owned()).collect() };
    let test_cases = [
        SelectionReuseTestCase {
            description: "the same frozen nodes reuse the plan",
            kept: &["model:orders", "sink:orders.a"],
            asked: &["model:orders", "sink:orders.a"],
            expected_reused: true,
        },
        SelectionReuseTestCase {
            description: "a model frozen without the sink the kept plan held plans again",
            kept: &["model:orders", "sink:orders.a"],
            asked: &["model:orders"],
            expected_reused: false,
        },
        SelectionReuseTestCase {
            description: "a model frozen with another of its sinks plans again",
            kept: &["model:orders", "sink:orders.a"],
            asked: &["model:orders", "sink:orders.b"],
            expected_reused: false,
        },
    ];
    for test_case in test_cases {
        let reuse: Mutex<Option<PlanReuse>> = Mutex::new(None);
        let (document, diffs) = finished_plan(false);
        let mut keep: PlanToKeep = plan_to_keep(3, "copy-1", &["orders"]);
        keep.key.selection = keys(test_case.kept);
        remember_plan(
            (&reuse, (REUSED_PLANS, REUSED_PLAN_BYTES)),
            keep,
            (&document, &diffs),
        );
        let mut asked: PlanKey = reuse_key(&["orders"]);
        asked.selection = keys(test_case.asked);
        let reused = reused_plan(&reuse, (3, "copy-1"), &asked, reuse_clock());
        assert_eq!(
            reused.is_some(),
            test_case.expected_reused,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_kept_plan_when_a_request_pins_other_jobs_then_it_plans_again() {
    let pinned = |settings: serde_json::Value| -> BTreeMap<String, PinnedJob> {
        BTreeMap::from([(
            "nightly".to_owned(),
            PinnedJob {
                selection: ["model:orders".to_owned()].into(),
                settings: serde_json::from_value(settings).expect("settings"),
            },
        )])
    };
    let test_cases = [
        PinnedReuseTestCase {
            description: "the same pinned jobs reuse the plan",
            kept: pinned(json!({"full_refresh": true})),
            asked: pinned(json!({"full_refresh": true})),
            given: (&[], &[]),
            expected_reused: true,
        },
        PinnedReuseTestCase {
            description: "a typed warehouse, which replaces the pinned jobs' own, plans again",
            kept: pinned(json!({"warehouse": "REPORTS_XS"})),
            asked: pinned(json!({"warehouse": "REPORTS_XS"})),
            given: (&[], &["warehouse"]),
            expected_reused: false,
        },
        PinnedReuseTestCase {
            description: "a pinned job with other settings plans again",
            kept: pinned(json!({"full_refresh": true})),
            asked: pinned(json!({"full_refresh": false})),
            given: (&[], &[]),
            expected_reused: false,
        },
        PinnedReuseTestCase {
            description: "a request that pins no job does not reuse one that pinned a job",
            kept: pinned(json!({"full_refresh": true})),
            asked: BTreeMap::new(),
            given: (&[], &[]),
            expected_reused: false,
        },
    ];
    for test_case in test_cases {
        let reuse: Mutex<Option<PlanReuse>> = Mutex::new(None);
        let (document, diffs) = finished_plan(false);
        let mut keep: PlanToKeep = plan_to_keep(3, "copy-1", &["orders"]);
        keep.key.jobs = test_case.kept;
        keep.key.given = test_case
            .given
            .0
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        remember_plan(
            (&reuse, (REUSED_PLANS, REUSED_PLAN_BYTES)),
            keep,
            (&document, &diffs),
        );
        let mut asked: PlanKey = reuse_key(&["orders"]);
        asked.jobs = test_case.asked;
        asked.given = test_case
            .given
            .1
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        let reused = reused_plan(&reuse, (3, "copy-1"), &asked, reuse_clock());
        assert_eq!(
            reused.is_some(),
            test_case.expected_reused,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_plan_request_when_deciding_whether_it_shows_what_changed_then_a_pinned_jobs_changed_counts()
 {
    let test_cases = [
        PlanChangesTestCase {
            description: "a typed --changed reads consumption",
            settings: json!({"changed": true}),
            job_settings: json!({}),
            expected_changes: true,
        },
        PlanChangesTestCase {
            description: "a pinned job's changed reads consumption, as a typed --changed does",
            settings: json!({}),
            job_settings: json!({"changed": ["definition", "source_data"]}),
            expected_changes: true,
        },
        PlanChangesTestCase {
            description: "a typed --changed=false replaces the job's changed",
            settings: json!({"changed": false}),
            job_settings: json!({"changed": true}),
            expected_changes: false,
        },
        PlanChangesTestCase {
            description: "neither reads none",
            settings: json!({}),
            job_settings: json!({"full_refresh": true}),
            expected_changes: false,
        },
    ];
    for test_case in test_cases {
        let settings: BTreeMap<String, Value> =
            serde_json::from_value(test_case.settings).expect("settings");
        let jobs = BTreeMap::from([(
            "changed_job".to_owned(),
            PinnedJob {
                selection: ["model:orders".to_owned()].into(),
                settings: serde_json::from_value(test_case.job_settings).expect("job settings"),
            },
        )]);
        assert_eq!(
            plans_changes(&settings, &jobs),
            test_case.expected_changes,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_more_finished_plans_than_kept_when_planning_then_the_oldest_is_dropped_and_a_newer_copy_drops_all()
 {
    let plan_bytes: usize = finished_plan_bytes();
    let test_cases = [
        PlanReuseBoundTestCase {
            description: "the oldest of one plan too many is dropped",
            limits: (REUSED_PLANS, REUSED_PLAN_BYTES, REUSED_PLANS + 1),
            newer_copy: false,
            asked: ("model_0", "copy-1"),
            expected_reused: false,
        },
        PlanReuseBoundTestCase {
            description: "the next oldest is kept",
            limits: (REUSED_PLANS, REUSED_PLAN_BYTES, REUSED_PLANS + 1),
            newer_copy: false,
            asked: ("model_1", "copy-1"),
            expected_reused: true,
        },
        PlanReuseBoundTestCase {
            description: "past the byte limit the oldest plan is dropped",
            limits: (REUSED_PLANS, 2 * plan_bytes, 3),
            newer_copy: false,
            asked: ("model_0", "copy-1"),
            expected_reused: false,
        },
        PlanReuseBoundTestCase {
            description: "the plans within the byte limit are kept",
            limits: (REUSED_PLANS, 2 * plan_bytes, 3),
            newer_copy: false,
            asked: ("model_1", "copy-1"),
            expected_reused: true,
        },
        PlanReuseBoundTestCase {
            description: "a plan larger than the byte limit is not kept",
            limits: (REUSED_PLANS, plan_bytes - 1, 1),
            newer_copy: false,
            asked: ("model_0", "copy-1"),
            expected_reused: false,
        },
        PlanReuseBoundTestCase {
            description: "a newer synced copy drops every kept plan",
            limits: (REUSED_PLANS, REUSED_PLAN_BYTES, REUSED_PLANS + 1),
            newer_copy: true,
            asked: ("model_1", "copy-2"),
            expected_reused: false,
        },
        PlanReuseBoundTestCase {
            description: "a plan of the newer copy is kept",
            limits: (REUSED_PLANS, REUSED_PLAN_BYTES, REUSED_PLANS + 1),
            newer_copy: true,
            asked: ("model_new", "copy-2"),
            expected_reused: true,
        },
    ];
    let (document, diffs) = finished_plan(false);
    for test_case in test_cases {
        let (most_plans, most_bytes, count) = test_case.limits;
        let reuse: Mutex<Option<PlanReuse>> = kept_plans(count, (most_plans, most_bytes));
        let newer: &[(&str, &str)] =
            [&[][..], &[("model_new", "copy-2")][..]][usize::from(test_case.newer_copy)];
        for &(name, version) in newer {
            remember_plan(
                (&reuse, (most_plans, most_bytes)),
                plan_to_keep(1, version, &[name]),
                (&document, &diffs),
            );
        }
        let (name, version) = test_case.asked;
        assert_eq!(
            reused_plan(&reuse, (1, version), &reuse_key(&[name]), reuse_clock()).is_some(),
            test_case.expected_reused,
            "{description}",
            description = test_case.description
        );
    }
}

#[test]
fn given_frozen_plan_settings_when_building_the_plan_arguments_then_run_request_settings_never_vary_a_kept_plan()
 {
    let test_cases = [
        PlanArgumentsTestCase {
            description: "build settings become the plan arguments the kept plan is keyed on",
            settings: json!({"changed": true}),
            expected_refused: false,
        },
        PlanArgumentsTestCase {
            description: "--no-job-settings belongs to the run request and never reaches a plan",
            settings: json!({"changed": true, "job_settings": false}),
            expected_refused: true,
        },
    ];
    let options = LocationServe {
        checkout: None,
        project_dir: "/project".into(),
        server_url: "http://127.0.0.1:1".into(),
        location_id: uuid::Uuid::nil(),
        target: "development".into(),
        image_id: None,
        metadata_reconcile_seconds: 3600,
        recall_delivery_seconds: None,
        safety_sync_seconds: 0,
        sync_retry_seconds: crate::native_commands::constants::METADATA_POLL_SECONDS,
        dev_events: false,
        plan_slots: 1,
    };
    for test_case in test_cases {
        let settings = serde_json::from_value(test_case.settings).expect("settings");
        let argv: Result<Vec<String>, String> =
            plan_arguments(&options, (&settings, RunCommand::Build));
        assert_eq!(
            argv.is_err(),
            test_case.expected_refused,
            "{description}: {argv:?}",
            description = test_case.description
        );
    }
}

#[cfg(unix)]
#[test]
fn given_a_runtime_that_reports_steps_while_planning_when_the_location_plans_then_each_step_reaches_it_in_order_before_the_plan()
 {
    let test_cases = [
        PlanStepsTestCase {
            description: "three steps, then the plan",
            script: r#"read line
echo '{"plan_progress":{"step":"Loading the synced warehouse state"}}'
echo '{"plan_progress":{"step":"Reading warehouse state"}}'
echo '{"plan_progress":{"step":"Building plan entries"}}'
echo '{"exit_code":0,"output":"{\"models\":[]}"}'
exec sleep 600"#,
            expected_steps: vec![
                "Loading the synced warehouse state",
                "Reading warehouse state",
                "Building plan entries",
            ],
            expected_error: None,
        },
        PlanStepsTestCase {
            description: "a step, then the interpreter exits without a plan",
            script: r#"read line
echo '{"plan_progress":{"step":"Reading warehouse state"}}'
exit 1"#,
            expected_steps: vec!["Reading warehouse state"],
            expected_error: Some(PLAN_NOT_PRODUCED),
        },
    ];
    for test_case in test_cases {
        let steps: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
        let on_step = |reported: &Value| {
            steps
                .borrow_mut()
                .push(reported["step"].as_str().unwrap_or_default().to_owned());
        };
        let planned = through_scripted_runtime(test_case.script, async |runtime| {
            run_plan(
                runtime,
                json!({"plan": {}}),
                on_step,
                std::future::pending(),
            )
            .await
            .expect("plan request")
            .expect("not stopped")
        });
        assert_eq!(
            (
                steps.borrow().clone(),
                planned.0["error"]["message"].as_str()
            ),
            (
                test_case
                    .expected_steps
                    .iter()
                    .map(|step| (*step).to_owned())
                    .collect::<Vec<String>>(),
                test_case.expected_error
            ),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_group_plans_runtime_lines_when_reporting_progress_then_each_step_names_the_member_it_belongs_to()
 {
    let test_cases = [GroupStepsTestCase {
        description: "two members, each with its own step",
        reported: vec![
            json!({"member": 1, "of": 2, "job": "orders_job"}),
            json!({"step": "Reading warehouse state"}),
            json!({"member": 2, "of": 2, "job": "refunds_job"}),
            json!({"step": "Building plan entries"}),
        ],
        expected_steps: vec![
            "Planning member 1 of 2: orders_job",
            "Planning member 1 of 2: orders_job · Reading warehouse state",
            "Planning member 2 of 2: refunds_job",
            "Planning member 2 of 2: refunds_job · Building plan entries",
        ],
    }];
    for test_case in test_cases {
        let steps: Vec<String> = test_case
            .reported
            .iter()
            .scan(String::new(), |member, reported| {
                let (current, step): (String, String) =
                    group_step(std::mem::take(member), reported);
                *member = current;
                Some(step)
            })
            .collect();
        assert_eq!(steps, test_case.expected_steps, "{}", test_case.description);
    }
}

#[test]
fn given_idle_plan_runtimes_when_a_group_plans_then_its_members_plan_across_them_in_group_order_and_the_runtimes_go_back()
 {
    const FIVE: &[&str] = &[
        "orders_job",
        "customers_job",
        "products_job",
        "inventory_job",
        "refunds_job",
    ];
    let test_cases = [
        SplitGroupPlanTestCase {
            description: "five members and two idle runtimes plan in three at once",
            idle: 2,
            jobs: FIVE,
            expected_planning_at_once: 3,
            expected_steps: &[
                "Planning member 1 of 5",
                "Planning member 2 of 5",
                "Planning member 3 of 5",
                "Planning member 4 of 5",
                "Planning member 5 of 5",
            ],
        },
        SplitGroupPlanTestCase {
            description: "with no runtime idle, the group's own plans every member",
            idle: 0,
            jobs: &["orders_job", "customers_job", "products_job"],
            expected_planning_at_once: 1,
            expected_steps: &[
                "Planning member 1 of 3",
                "Planning member 2 of 3",
                "Planning member 3 of 3",
            ],
        },
        SplitGroupPlanTestCase {
            description: "more idle runtimes than members borrows one per other member",
            idle: 3,
            jobs: &["orders_job", "customers_job"],
            expected_planning_at_once: 2,
            expected_steps: &["Planning member 1 of 2", "Planning member 2 of 2"],
        },
    ];
    for test_case in test_cases {
        let ((jobs, steps), (at_once, left)) =
            planned_across((test_case.idle, &[]), test_case.jobs);
        let members: Vec<&str> = steps
            .iter()
            .filter_map(|step| step.split_once(':').map(|(member, _)| member))
            .collect();
        assert_eq!(
            ((jobs, members), (at_once, left)),
            (
                (
                    test_case.jobs.iter().map(|job| (*job).to_owned()).collect(),
                    test_case.expected_steps.to_vec()
                ),
                (test_case.expected_planning_at_once, test_case.idle)
            ),
            "{}: each member's plan comes back in its place, members are numbered across the group as they start, no more runtimes plan than are idle, and each borrowed one goes back",
            test_case.description
        );
    }
}

#[test]
fn given_a_group_claimed_while_other_slots_poll_when_it_plans_then_it_takes_up_each_runtime_they_give_back()
 {
    let test_cases = [
        ContendedGroupTestCase {
            description: "one slot plans every member in its own runtime",
            slots: 1,
            busy: 0,
            expected_shares: &[67],
        },
        ContendedGroupTestCase {
            description: "four slots, three polling when the group is dealt, plan in all four",
            slots: 4,
            busy: 0,
            expected_shares: &[16, 17, 17, 17],
        },
        ContendedGroupTestCase {
            description: "four slots, one planning other work, plan in even shares across the three it leaves",
            slots: 4,
            busy: 1,
            expected_shares: &[22, 22, 23],
        },
    ];
    for test_case in test_cases {
        let (jobs, shares, idle) = contended_group(
            (test_case.slots, test_case.busy),
            std::time::Duration::from_millis(100),
        );
        assert_eq!(
            (jobs, shares, idle),
            (
                (0..67)
                    .map(|job| format!("job_{job:02}"))
                    .collect::<Vec<_>>(),
                test_case.expected_shares.to_vec(),
                test_case.slots - 1 - test_case.busy,
            ),
            "{}: every member's plan comes back in its place, the group plans in one even share per runtime it gets, taking each runtime a polling slot gives back but never one another plan holds, and each borrowed one goes back",
            test_case.description
        );
    }
}

#[test]
fn given_members_planning_across_runtimes_when_they_report_steps_then_the_member_shown_never_goes_back()
 {
    const FIVE: &[&str] = &[
        "orders_job",
        "customers_job",
        "products_job",
        "inventory_job",
        "refunds_job",
    ];
    let test_cases = [
        MemberStepsTestCase {
            description: "the group's own runtime plans every member",
            idle: 0,
            expected_started: &[1, 2, 3, 4, 5],
        },
        MemberStepsTestCase {
            description: "two idle runtimes share the members",
            idle: 2,
            expected_started: &[1, 2, 3, 4, 5],
        },
        MemberStepsTestCase {
            description: "every other member gets an idle runtime",
            idle: 4,
            expected_started: &[1, 2, 3, 4, 5],
        },
    ];
    for test_case in test_cases {
        let ((_, steps), _) = planned_across((test_case.idle, &["Generating plan"]), FIVE);
        let shown: Vec<usize> = steps
            .iter()
            .filter_map(|step| {
                let rest = step.strip_prefix("Planning member ")?;
                rest.split_once(' ')?.0.parse().ok()
            })
            .collect();
        let started: Vec<usize> = steps
            .iter()
            .filter(|step| !step.contains(" · "))
            .filter_map(|step| step.strip_prefix("Planning member "))
            .filter_map(|rest| rest.split_once(' ')?.0.parse().ok())
            .collect();
        assert!(
            shown.is_sorted(),
            "{}: a step of an earlier member never follows a later member's start: {steps:?}",
            test_case.description
        );
        assert_eq!(
            started, test_case.expected_started,
            "{}: every member is numbered once, in the order it starts",
            test_case.description
        );
    }
}

#[test]
fn given_plan_runtimes_when_a_plan_slot_takes_one_then_it_gets_the_lowest_idle_slot_even_after_runtimes_come_back_out_of_order()
 {
    let test_cases = [
        LendOrderTestCase {
            description: "a slot's first plan takes the first slot's runtime",
            group_borrows: 0,
            expected_slots: (0, 0),
        },
        LendOrderTestCase {
            description: "the first slot's runtime comes back before a group's borrowed runtimes",
            group_borrows: 2,
            expected_slots: (0, 0),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            lent_slots(3, test_case.group_borrows),
            test_case.expected_slots,
            "{}: a plan slot takes the first slot's runtime, the one most likely to have compiled the published version, whenever it is idle",
            test_case.description
        );
    }
}

#[test]
fn given_a_frozen_selection_when_naming_it_for_a_plan_then_each_key_selects_what_it_froze() {
    let test_cases = [
        SelectedNamesTestCase {
            description: "a model is selected by its name",
            selection: &["model:orders"],
            expected_names: &["orders"],
        },
        SelectedNamesTestCase {
            description: "a load keeps its key, since its bare name selects nothing",
            selection: &["load:raw_orders"],
            expected_names: &["load:raw_orders"],
        },
        SelectedNamesTestCase {
            description: "a singular audit is selected as an audit, not as a node of its name",
            selection: &["audit:orders_have_payments"],
            expected_names: &["audit:orders_have_payments"],
        },
        SelectedNamesTestCase {
            description: "an attached audit is selected by its name, without its target",
            selection: &["audit:unique_order_id:model:orders:order_id"],
            expected_names: &["audit:unique_order_id"],
        },
        SelectedNamesTestCase {
            description: "a sink without its model keeps its key",
            selection: &["sink:orders.serving"],
            expected_names: &["sink:orders.serving"],
        },
        SelectedNamesTestCase {
            description: "a sink comes back through its model's name, not as a named sink",
            selection: &["model:orders", "sink:orders.serving"],
            expected_names: &["orders"],
        },
        SelectedNamesTestCase {
            description: "a model whose name starts another model's leaves that model's sink named",
            selection: &["model:orders", "sink:orders_daily.serving"],
            expected_names: &["orders", "sink:orders_daily.serving"],
        },
    ];
    for test_case in test_cases {
        let selection = test_case
            .selection
            .iter()
            .map(|key| (*key).to_owned())
            .collect();
        assert_eq!(
            selected_names(&selection, &BTreeMap::new()),
            Ok(test_case
                .expected_names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_serving_location_when_it_stops_then_each_plan_runtime_channel_closes_so_its_interpreter_stops()
 {
    let test_cases = [
        HeldRuntimesTestCase {
            description: "one plan slot",
            runtimes: 1,
            expected_open: (&[true], &[false]),
        },
        HeldRuntimesTestCase {
            description: "four plan slots, one of which planned",
            runtimes: 4,
            expected_open: (&[true, true, true, true], &[false, false, false, false]),
        },
    ];
    for test_case in test_cases {
        let (before, after) = runtimes_after_the_hold(test_case.runtimes);
        assert_eq!(
            (before.as_slice(), after.as_slice()),
            test_case.expected_open,
            "{}: the runtimes stay open while the location serves and close once it stops",
            test_case.description
        );
    }
}

#[test]
fn given_plan_slots_when_one_holds_a_newer_copy_while_another_plans_then_each_plans_from_the_copy_it_reports()
 {
    let test_cases = [
        CopiesReadTestCase {
            description: "a second slot replaces the copy the first slot's plan holds",
            versions: &["copy-1", "copy-2"],
            expected_read: &[("copy-1", "copy-1"), ("copy-2", "copy-2")],
        },
        CopiesReadTestCase {
            description: "three slots replace the copy in turn",
            versions: &["copy-1", "copy-2", "copy-3"],
            expected_read: &[
                ("copy-1", "copy-1"),
                ("copy-2", "copy-2"),
                ("copy-3", "copy-3"),
            ],
        },
    ];
    for test_case in test_cases {
        let (read, left) = copies_read_by_slots(test_case.versions);
        let read: Vec<(&str, &str)> = read
            .iter()
            .map(|(reported, read)| (reported.as_str(), read.as_str()))
            .collect();
        assert_eq!(
            (read.as_slice(), left),
            (test_case.expected_read, 0),
            "{}: each plan's runtime reads the copy its slot reports, and each plan's file goes when it ends",
            test_case.description
        );
    }
}

#[test]
fn given_two_cold_slots_when_planning_then_the_second_validates_the_first_compatible_copy() {
    let test_cases = [
        ConcurrentCopyTestCase {
            description: "both slots need only catalog data",
            consumption: [false, false],
            expected_versions: [None, Some("current")],
        },
        ConcurrentCopyTestCase {
            description: "the first copy already includes history",
            consumption: [true, false],
            expected_versions: [None, Some("current")],
        },
        ConcurrentCopyTestCase {
            description: "the second slot needs missing history",
            consumption: [false, true],
            expected_versions: [None, None],
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            concurrent_copy_reads(test_case.consumption),
            test_case
                .expected_versions
                .map(|version| version.map(str::to_owned)),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_an_unchanged_held_copy_when_a_plan_slot_pins_it_then_it_pins_only_a_copy_no_other_slot_replaced()
 {
    let test_cases = [
        UnchangedCopyTestCase {
            description: "the copy is still held",
            replaced_by: &[],
            expected_pinned: Some(("copy-1", "copy-1")),
        },
        UnchangedCopyTestCase {
            description: "another slot replaced it with a newer copy",
            replaced_by: &["copy-2"],
            expected_pinned: None,
        },
    ];
    for test_case in test_cases {
        let pinned: Option<(String, String)> = pinned_when_unchanged(test_case.replaced_by);
        assert_eq!(
            pinned
                .as_ref()
                .map(|(reported, read)| (reported.as_str(), read.as_str())),
            test_case.expected_pinned,
            "{}: a slot pins the copy the server called unchanged only while that copy is held",
            test_case.description
        );
    }
}

#[cfg(unix)]
#[test]
fn given_a_group_plan_interpreter_reply_when_the_location_reads_it_then_a_refused_group_gives_each_member_its_failure()
 {
    let test_cases = [
        GroupReplyTestCase {
            description: "a group refused, as its version was replaced, with no member planned",
            script: r#"read line
echo '{"members":[],"failed":{"code":"plan_failed","message":"version 7 was replaced; plan again"}}'
exec sleep 600"#,
            expected_messages: [
                "version 7 was replaced; plan again",
                "version 7 was replaced; plan again",
            ],
        },
        GroupReplyTestCase {
            description: "a group stopped before any member, with no failure",
            script: r#"read line
echo '{"members":[]}'
exec sleep 600"#,
            expected_messages: [PLAN_NOT_PRODUCED, PLAN_NOT_PRODUCED],
        },
        GroupReplyTestCase {
            description: "an interpreter that exits without a reply",
            script: "read line\nexit 1",
            expected_messages: [PLAN_NOT_PRODUCED, PLAN_NOT_PRODUCED],
        },
    ];
    for test_case in test_cases {
        let planned = through_scripted_runtime(test_case.script, async |runtime| {
            run_group_plan(
                runtime,
                json!({"group_plan": {}}),
                (2, |_: &Value| {}),
                std::future::pending(),
            )
            .await
            .expect("group plan request")
            .expect("not stopped")
        });
        let messages: Vec<&str> = planned
            .iter()
            .map(|(document, _)| document["error"]["message"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            messages, test_case.expected_messages,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_plan_slot_waiting_for_a_borrowed_runtime_when_the_published_version_changes_meanwhile_then_it_checks_the_plan_against_the_version_current_at_its_claim()
 {
    let test_cases = [
        SlotWaitTestCase {
            description: "version 2 published while the slot waited, so its plan on version 2 plans",
            meanwhile: Some(2),
            claimed: 2,
            expected_outcome: "plan",
        },
        SlotWaitTestCase {
            description: "still version 1, so a plan on version 2 is superseded",
            meanwhile: Some(1),
            claimed: 2,
            expected_outcome: "superseded",
        },
        SlotWaitTestCase {
            description: "no version served once it claims, so the plan is superseded",
            meanwhile: None,
            claimed: 2,
            expected_outcome: "superseded",
        },
        SlotWaitTestCase {
            description: "no version served once it claims, so a plan on the version it waited on is superseded too",
            meanwhile: None,
            claimed: 1,
            expected_outcome: "superseded",
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            slot_outcome_after_waiting((test_case.meanwhile, test_case.claimed)),
            test_case.expected_outcome,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_idle_plan_slots_when_no_plan_waits_then_together_they_poll_once_per_idle_interval() {
    let test_cases = [
        IdleSlotPollsTestCase {
            description: "one slot",
            slots: 1,
            intervals: 1,
            changed_tenths: None,
            expected_polls: 2,
        },
        IdleSlotPollsTestCase {
            description: "four slots poll no more often than one",
            slots: 4,
            intervals: 1,
            changed_tenths: None,
            expected_polls: 2,
        },
        IdleSlotPollsTestCase {
            description: "an edit just before the shared deadline wakes the slots, which still poll at the deadline",
            slots: 2,
            intervals: 1,
            changed_tenths: Some(7),
            expected_polls: 2,
        },
    ];
    for test_case in test_cases {
        let window = LOCATION_WORK_IDLE_POLL * test_case.intervals + LOCATION_WORK_IDLE_POLL / 2;
        assert_eq!(
            idle_slot_polls(
                test_case.slots,
                (
                    window,
                    test_case
                        .changed_tenths
                        .map(|tenths| LOCATION_WORK_IDLE_POLL * tenths / 10),
                ),
            ),
            test_case.expected_polls,
            "{}",
            test_case.description
        );
    }
}
