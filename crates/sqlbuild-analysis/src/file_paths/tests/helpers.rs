//! Shared timing for the file path tests.

use std::time::{Duration, Instant};

use crate::file_paths::main::anchor_file_paths::anchor_file_paths;

/// The project root the file path tests anchor under.
const ROOT: &str = "/work/shop";

/// The fastest of three anchorings of `sql`, so a runner pausing once does not decide the time.
pub(super) fn fastest_anchoring(sql: &str) -> Duration {
    (0..3)
        .map(|_| {
            let started: Instant = Instant::now();
            assert_eq!(
                anchor_file_paths(sql, ROOT).matches("'/work/shop/").count(),
                1
            );
            started.elapsed()
        })
        .min()
        .unwrap_or_default()
}
