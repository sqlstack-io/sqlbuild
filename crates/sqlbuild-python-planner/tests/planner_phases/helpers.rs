//! Stop marker files the plan stop contract writes and removes.

use std::path::PathBuf;

use crate::planner_phases::tests::test_types::Scratch;

/// A marker path of this test process's own that does not exist yet.
pub(crate) fn absent_marker(name: &str) -> Scratch {
    Scratch(std::env::temp_dir().join(format!("sqb-plan-stop-{}-{name}", std::process::id())))
}

/// A marker path of this test process's own, written as a server that stopped waiting writes it.
pub(crate) fn written_marker(name: &str) -> Scratch {
    let marker = absent_marker(name);
    std::fs::write(&marker.0, b"").expect("marker");
    marker
}

/// The marker's path, for a plan to hold.
pub(crate) fn held(marker: &Scratch) -> Option<PathBuf> {
    Some(marker.0.clone())
}
