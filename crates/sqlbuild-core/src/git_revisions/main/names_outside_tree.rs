//! Whether a failed base compile's output names a path outside the exported project.

use std::path::Path;

/// Whether `detail` names a path in the work directory `work` that is not in the project `tree`.
#[must_use]
pub fn names_outside_tree(detail: &str, (work, tree): (&Path, &Path)) -> bool {
    let work: String = work.to_string_lossy().into_owned();
    let tree: String = tree.to_string_lossy().into_owned();
    detail
        .match_indices(&work)
        .any(|(at, _)| !within(&detail[at..], &tree))
}

/// Whether `text` starts with the path `tree` itself or a path below it, not `tree2` or `tree.bak`.
fn within(text: &str, tree: &str) -> bool {
    text.strip_prefix(tree).is_some_and(|after| {
        after
            .chars()
            .next()
            .is_none_or(|next| !(next.is_alphanumeric() || "-_.".contains(next)))
    })
}
