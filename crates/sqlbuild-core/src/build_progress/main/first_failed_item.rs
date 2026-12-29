//! The failure a failed build reports first: the first entry of its `Failed (N):` list.

use crate::build_progress::_helpers::footer::failed_items;
use crate::build_progress::models::{BuildResultText, FailedItem, PythonNodeText};

/// The first counted failure, `None` when nothing failed.
#[must_use]
pub fn first_failed_item(
    result: &BuildResultText,
    python: &[PythonNodeText],
) -> Option<FailedItem> {
    failed_items(result, python).into_iter().next()
}
