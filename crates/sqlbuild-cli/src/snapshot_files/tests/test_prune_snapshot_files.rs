use std::collections::BTreeSet;

use sqlbuild_cache::project_snapshot::models::PathStamp;
use uuid::Uuid;

use crate::native_commands::_helpers::command::paths::location_watch;
use crate::snapshot_files::constants::SNAPSHOT_FILES_DIRECTORY;
use crate::snapshot_files::main::write_snapshot_files::write_snapshot_files;
use crate::snapshot_files::tests::helpers::{snapshot, write_files};
use crate::snapshot_files::tests::test_types::PruneSnapshotFilesTestCase;
use dagnet_cli::snapshot_files::main::prune_snapshot_files::prune_snapshot_files;
use dagnet_cli::snapshot_files::main::snapshot_copy::snapshot_copy;

#[test]
fn given_copies_of_two_locations_when_pruning_one_then_only_its_unkept_copies_and_unlisted_contents_go()
 {
    let test_cases = [
        PruneSnapshotFilesTestCase {
            description: "an unkept copy goes; a content another location's copy lists stays",
            copies: &[
                (true, 0, "select 1 as kept"),
                (true, 1, "select 1 as shared"),
                (true, 2, "select 1 as dropped"),
                (false, 3, "select 1 as shared"),
            ],
            kept: &[0],
            expected_copies: &[0, 3],
            expected_contents: &["select 1 as kept", "select 1 as shared"],
        },
        PruneSnapshotFilesTestCase {
            description: "nothing kept removes every copy of the location and only its contents",
            copies: &[
                (true, 0, "select 1 as old"),
                (false, 1, "select 1 as other"),
            ],
            kept: &[],
            expected_copies: &[1],
            expected_contents: &["select 1 as other"],
        },
    ];
    let (pruned, other): (Uuid, Uuid) = (Uuid::from_u128(7), Uuid::from_u128(8));
    for test_case in test_cases {
        let project = tempfile::tempdir().expect("temporary project");
        for (in_pruned, index, text) in test_case.copies {
            write_files(project.path(), &[("models/orders.sql", text)]);
            let stamps: Vec<PathStamp> = location_watch(project.path()).observed.0;
            let location: Uuid = [other, pruned][usize::from(*in_pruned)];
            write_snapshot_files(project.path(), (location, snapshot(*index)), &stamps)
                .expect("write copy");
        }
        let kept: BTreeSet<Uuid> = test_case.kept.iter().copied().map(snapshot).collect();

        prune_snapshot_files(
            &project.path().join(SNAPSHOT_FILES_DIRECTORY),
            pruned,
            &kept,
        )
        .expect("prune");

        let left: Vec<usize> = test_case
            .copies
            .iter()
            .filter(|(in_pruned, index, _)| {
                let location: Uuid = [other, pruned][usize::from(*in_pruned)];
                snapshot_copy(
                    &project.path().join(SNAPSHOT_FILES_DIRECTORY),
                    (location, snapshot(*index)),
                )
                .is_some()
            })
            .map(|(_, index, _)| *index)
            .collect();
        assert_eq!(left, test_case.expected_copies, "{}", test_case.description);
        let contents: BTreeSet<String> =
            std::fs::read_dir(project.path().join(".sqlbuild/snapshots/blobs"))
                .expect("contents")
                .flatten()
                .map(|entry| std::fs::read_to_string(entry.path()).expect("content"))
                .collect();
        let expected: BTreeSet<String> = test_case
            .expected_contents
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(contents, expected, "{}", test_case.description);
    }
}
