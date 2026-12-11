//! A plan whose stop marker exists ends before its next step instead of running it. The step starts through `started_step`, the decision `checked_step` turns into the plan's error; that error is a Python exception, which a native test binary can't build.

use crate::planner_phases::_helpers::timing::timings::started_step;
use crate::planner_phases::main::timing::plan_stop_requested::plan_stop_requested;
use crate::planner_phases::models::PlanStopMarker;
use crate::planner_phases::tests::helpers::{absent_marker, held, written_marker};
use crate::planner_phases::tests::test_types::{GroupStopTestCase, PlanStepStopTestCase};

#[test]
fn given_a_plan_stop_marker_when_a_step_starts_then_the_step_runs_only_while_the_marker_is_absent()
{
    let written = written_marker("written");
    let absent = absent_marker("absent");
    let test_cases = [
        PlanStepStopTestCase {
            description: "no marker held",
            marker: None,
            expected_ran: true,
        },
        PlanStepStopTestCase {
            description: "a marker not yet written",
            marker: held(&absent),
            expected_ran: true,
        },
        PlanStepStopTestCase {
            description: "a marker written when the server stopped waiting",
            marker: held(&written),
            expected_ran: false,
        },
    ];
    for test_case in test_cases {
        let _held = PlanStopMarker::enter(test_case.marker);
        let started = started_step("Compiling");
        assert_eq!(
            (started.is_some(), plan_stop_requested()),
            (test_case.expected_ran, !test_case.expected_ran),
            "{}: the step starts unless the plan was asked to stop, which ends it before the step",
            test_case.description
        );
    }
}

#[test]
fn given_a_member_plan_inside_a_stopped_group_when_it_ends_then_the_group_still_reads_as_stopped() {
    let test_cases = [GroupStopTestCase {
        description: "a member planned under its group's written marker",
        expected_stopped_after_member: true,
        expected_stopped_after_group: false,
    }];
    for test_case in test_cases {
        let written = written_marker("group");
        let group = PlanStopMarker::enter(held(&written));
        drop(PlanStopMarker::enter(held(&written)));
        let stopped_after_member = plan_stop_requested();
        drop(group);
        assert_eq!(
            (stopped_after_member, plan_stop_requested()),
            (
                test_case.expected_stopped_after_member,
                test_case.expected_stopped_after_group
            ),
            "{}: a member's marker gives way to its group's when it ends, and the group's to none",
            test_case.description
        );
    }
}
