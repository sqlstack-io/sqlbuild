//! A plan whose stop marker exists ends before its next step instead of running it.

use std::cell::Cell;

use crate::planner_phases::main::timing::plan_stop_requested::plan_stop_requested;
use crate::planner_phases::main::timing::timed::timed;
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
        let ran = Cell::new(false);
        let result: pyo3::PyResult<u8> = timed("Compiling", || {
            ran.set(true);
            Ok(1)
        });
        assert_eq!(
            (ran.get(), result.is_ok(), plan_stop_requested()),
            (
                test_case.expected_ran,
                test_case.expected_ran,
                !test_case.expected_ran
            ),
            "{}: the step runs unless the plan was asked to stop, which ends it with an error",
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
