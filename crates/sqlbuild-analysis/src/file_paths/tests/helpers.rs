//! Shared timing for the file path tests.

use std::time::{Duration, Instant};

use crate::file_paths::main::anchor_file_paths::anchor_file_paths;

/// The project root the file path tests anchor under.
const ROOT: &str = "/work/shop";

/// The fastest of three anchorings of each of `shallow` and `deep`, taken in turn so a runner pausing does not land on one side only.
pub(super) fn fastest_anchorings(shallow: &str, deep: &str) -> (Duration, Duration) {
    let anchoring = |sql: &str| {
        let started: Instant = Instant::now();
        assert_eq!(
            anchor_file_paths(sql, ROOT).matches("'/work/shop/").count(),
            1
        );
        started.elapsed()
    };
    let mut fastest: (Duration, Duration) = (Duration::MAX, Duration::MAX);
    for _ in 0..3 {
        fastest.0 = fastest.0.min(anchoring(shallow));
        fastest.1 = fastest.1.min(anchoring(deep));
    }
    fastest
}
