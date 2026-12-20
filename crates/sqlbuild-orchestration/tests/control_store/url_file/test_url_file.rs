//! A rotated control database password reaches a running server through its URL file, with no restart.

use crate::control_store::main::open_store::open_store;
use crate::control_store::tests::store_helpers::{
    close_store, close_test_store, open_test_store, run,
};
use crate::control_store::tests::store_test_types::Backend;
use crate::control_store::tests::url_file::helpers::{
    administer, drop_role, finishes, password_checked_role, reads, with_password,
};
use crate::control_store::tests::url_file::test_types::RotationTestCase;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::models::{ControlStore, TransactionMode};

#[test]
fn given_a_server_whose_control_url_comes_from_a_file_when_the_password_is_rotated_and_the_file_rewritten_then_new_work_connects_and_open_work_finishes()
 {
    let test_cases = [
        RotationTestCase {
            description: "the file holds the new password",
            rewritten: "second",
            expected_reads: (vec![true, true, true, true], true),
        },
        RotationTestCase {
            description: "the file still holds the old password",
            rewritten: "first",
            expected_reads: (vec![false, false, false, false], true),
        },
    ];
    for test_case in test_cases {
        run(async {
            let Some(fixture) = open_test_store(Backend::Postgres).await else {
                return;
            };
            let (role, checked) = password_checked_role(&fixture).await;
            let Some(url) = checked else {
                assert!(
                    std::env::var_os("SQLBUILD_TEST_POSTGRES_CHECKS_PASSWORDS").is_none(),
                    "{}: the native tests' PostgreSQL is marked as checking passwords, but it let any password in",
                    test_case.description
                );
                eprintln!(
                    "skipped {}: this PostgreSQL lets any password in, so a rotated password can't be seen; the Native workspace checks job runs it against a server that checks passwords",
                    test_case.description
                );
                drop_role(&fixture.store, &role).await;
                close_test_store(fixture).await;
                return;
            };
            let directory = tempfile::tempdir().expect("secret directory");
            let path = directory.path().join("control-database-url");
            std::fs::write(&path, format!("{}\n", with_password(&url, "first")))
                .expect("write the URL file");
            let first = ControlStore::read_url_file(&path).expect("read the URL file");
            let store = open_store(&first)
                .await
                .expect("open with the first password");
            store.follow_url_file((&path, &first));
            let in_flight = begin(&store, TransactionMode::Read)
                .await
                .expect("work begun before the rotation");

            administer(
                &fixture.store,
                &format!("ALTER ROLE {role} PASSWORD 'second'"),
            )
            .await;
            std::fs::write(
                &path,
                format!("{}\n", with_password(&url, test_case.rewritten)),
            )
            .expect("rewrite the URL file");
            let new_work = futures_util::future::join_all((0..4).map(|_| reads(&store))).await;
            let open_work = finishes(in_flight).await;

            assert_eq!(
                (new_work, open_work),
                test_case.expected_reads,
                "{}",
                test_case.description
            );
            close_store(store).await;
            drop_role(&fixture.store, &role).await;
            close_test_store(fixture).await;
        });
    }
}
