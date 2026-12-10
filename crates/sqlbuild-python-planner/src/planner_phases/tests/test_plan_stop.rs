//! A plan whose stop marker exists ends before its next step instead of running it.

use std::cell::Cell;

use crate::planner_phases::main::timing::plan_stop_requested::plan_stop_requested;
use crate::planner_phases::main::timing::timed::timed;
use crate::planner_phases::models::PlanStopMarker;

/// A path of this test process's own under the system temporary directory, removed when dropped.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("sqb-plan-stop-{}-{name}", std::process::id())))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn given_a_plan_stop_marker_when_a_step_starts_then_the_step_runs_only_while_the_marker_is_absent() {
    let written = Scratch::new("written");
    std::fs::write(&written.0, b"").expect("marker");
    let absent = Scratch::new("absent");
    let test_cases = [
        ("no marker held", None, true),
        ("a marker not yet written", Some(absent.0.clone()), true),
        ("a marker written when the server stopped waiting", Some(written.0.clone()), false),
    ];
    for (description, marker, expected_ran) in test_cases {
        let _held = PlanStopMarker::enter(marker);
        let ran = Cell::new(false);
        let result: pyo3::PyResult<u8> = timed("Compiling", || {
            ran.set(true);
            Ok(1)
        });
        assert_eq!(
            (ran.get(), result.is_ok(), plan_stop_requested()),
            (expected_ran, expected_ran, !expected_ran),
            "{description}: the step runs unless the plan was asked to stop, which ends it with an error"
        );
    }
}

#[test]
fn given_a_member_plan_inside_a_stopped_group_when_it_ends_then_the_group_still_reads_as_stopped() {
    let written = Scratch::new("group");
    std::fs::write(&written.0, b"").expect("marker");
    let group = PlanStopMarker::enter(Some(written.0.clone()));
    {
        let _member = PlanStopMarker::enter(Some(written.0.clone()));
    }
    let stopped_after_member = plan_stop_requested();
    drop(group);
    assert_eq!(
        (stopped_after_member, plan_stop_requested()),
        (true, false),
        "a member's marker gives way to its group's when it ends, and the group's to none"
    );
}
