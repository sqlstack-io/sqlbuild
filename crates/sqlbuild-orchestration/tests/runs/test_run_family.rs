//! A run page reads its family of runs as the changes since the version it holds.

use std::collections::{BTreeMap, BTreeSet};

use crate::control_store::tests::store_helpers::{open_test_store, run};
use crate::control_store::tests::store_test_types::Backend;
use crate::run_core::runs::models::NodeOutcome;
use crate::runs::tests::claim_helpers::finish;
use crate::runs::tests::retry_helpers::{
    apply_run_family, run_family, start_member_retry_group, view_only,
};
use crate::runs::tests::test_types::RunFamilyTestCase;
use crate::store_migrations::main::migrate_store::migrate_store;
use dagnet_server::runs::models::RunOutcome;

#[test]
fn given_a_group_run_page_when_it_reads_its_family_since_its_version_then_only_what_moved_comes_back_and_it_holds_a_full_read()
 {
    let test_cases = [
        RunFamilyTestCase {
            description: "SQLite",
            backend: Backend::Sqlite,
            expected_carried_under_way: 2,
        },
        RunFamilyTestCase {
            description: "PostgreSQL",
            backend: Backend::Postgres,
            expected_carried_under_way: 2,
        },
    ];
    for test_case in test_cases {
        run(async {
            let fixture = open_test_store(test_case.backend)
                .await
                .expect("required backend");
            let store = &fixture.store;
            migrate_store(store).await.expect("migrate");
            let started = start_member_retry_group(store, (false, view_only())).await;
            let scope = (started.location_id, "development");
            let group = started.group;
            let first = run_family(store, scope, (group, None)).await;
            assert!(
                first.full && first.runs.len() == first.run_ids.len() && first.run_ids.len() > 2,
                "{}: a first read carries the group and every member: {:?}",
                test_case.description,
                first.run_ids
            );
            let mut held = BTreeMap::new();
            apply_run_family(&mut held, &first);
            // Nothing moved: the same family at the same version, carrying the group run and the member a worker
            // claimed, which change under way, and none of the members waiting in the queue.
            let again = run_family(store, scope, (group, Some(first.version))).await;
            let staging = started.staging.request.run_id;
            assert_eq!(
                (
                    again.full,
                    again.version,
                    &again.run_ids,
                    again
                        .runs
                        .iter()
                        .map(|run| run.run_id)
                        .collect::<BTreeSet<_>>()
                ),
                (
                    false,
                    first.version,
                    &first.run_ids,
                    BTreeSet::from([group, staging])
                ),
                "{}: a read at the version held carries only what changes under way",
                test_case.description
            );
            assert_eq!(
                again.runs.len(),
                test_case.expected_carried_under_way,
                "{}: the group run and the claimed member, each once",
                test_case.description
            );
            // The staging member ends: its record comes back ended, and the page then holds what a full read holds.
            finish(
                store,
                &started.staging,
                (NodeOutcome::Success, RunOutcome::Success),
            )
            .await;
            let moved = run_family(store, scope, (group, Some(first.version))).await;
            assert!(
                moved.version > first.version
                    && moved
                        .runs
                        .iter()
                        .any(|run| run.run_id == staging && run.status.is_terminal()),
                "{}: the member that ended comes back ended past the version held",
                test_case.description
            );
            apply_run_family(&mut held, &moved);
            let full = run_family(store, scope, (group, None)).await;
            let mut whole = BTreeMap::new();
            apply_run_family(&mut whole, &full);
            assert_eq!(
                (held, &moved.run_ids),
                (whole, &full.run_ids),
                "{}: the answers applied in turn hold what a full read holds",
                test_case.description
            );
            // Read again with nothing moved: the ended member stays in the family but does not come back.
            let after = run_family(store, scope, (group, Some(moved.version))).await;
            assert!(
                after.run_ids.contains(&staging)
                    && after.runs.iter().all(|run| run.run_id != staging),
                "{}: an ended run that did not move is not read again",
                test_case.description
            );
            assert!(
                !run_family(store, scope, (staging, Some(moved.version)))
                    .await
                    .full
                    && run_family(store, scope, (group, Some(full.version + 1)))
                        .await
                        .full,
                "{}: a version the family never had is answered in full",
                test_case.description
            );
        });
    }
}
