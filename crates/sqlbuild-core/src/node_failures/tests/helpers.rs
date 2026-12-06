//! Failure parts and raised exceptions the record tests build from.

use crate::node_failures::models::{FailureParts, RaisedException};

/// Parts recording the loader `raw_events` as failed in its read phase with code N001.
pub(super) fn parts(reason: Option<&str>, error: Option<RaisedException>) -> FailureParts {
    FailureParts {
        node: "raw_events".to_owned(),
        code_path: "sqlbuild.executor.load.main._execute.execute_loader".to_owned(),
        reason: reason.map(str::to_owned),
        error,
        phase: Some("read".to_owned()),
        code: Some("N001".to_owned()),
        ..FailureParts::default()
    }
}

/// An exception of `type_name` raised with `message`, at `place` when given.
pub(super) fn raised(
    type_name: &str,
    message: &str,
    place: Option<&str>,
) -> Option<RaisedException> {
    Some(RaisedException {
        type_name: type_name.to_owned(),
        message: message.to_owned(),
        place: place.map(str::to_owned),
    })
}
