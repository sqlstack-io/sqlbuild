use std::collections::BTreeSet;
use std::path::PathBuf;

use uuid::Uuid;

use crate::native_commands::_helpers::command::paths::location_watch;
use crate::snapshot_files::main::snapshot_copy::snapshot_copy;
use crate::snapshot_files::main::write_snapshot_files::write_snapshot_files;
use crate::snapshot_files::tests::helpers::{file_names, snapshot, write_files};
use crate::snapshot_files::tests::test_types::WriteSnapshotFilesTestCase;

#[test]
fn given_published_project_when_writing_snapshot_files_then_copy_holds_its_files_without_env_files()
{
    let test_cases = [
        WriteSnapshotFilesTestCase {
            description: "env files, local databases and generated folders stay out, and equal files share one content",
            files: &[
                (
                    "sqlbuild_project.toml",
                    "name = \"orders\"\nadapter = \"duckdb\"\n[connections.local]\ndatabase = \"warehouse.duckdb\"\n[targets.prod]\nschema = \"main\"\nenv_file = \"conf/prod.env\"\n",
                ),
                ("models/orders.sql", "select 1 as order_id"),
                ("models/customers.sql", "select 1 as order_id"),
                ("macros/money.py", "def cents(value):\n    return value\n"),
                (".env", "WAREHOUSE_PASSWORD=secret"),
                ("conf/prod.env", "WAREHOUSE_PASSWORD=other"),
                ("warehouse.duckdb", "database"),
                ("target/cache.json", "{}"),
                ("__pycache__/money.pyc", "bytecode"),
            ],
            expected_copied: &[
                "macros/money.py",
                "models/customers.sql",
                "models/orders.sql",
                "sqlbuild_project.toml",
            ],
            expected_contents: 3,
        },
    ];
    for test_case in test_cases {
        let project = tempfile::tempdir().expect("temporary project");
        write_files(project.path(), test_case.files);
        let location: Uuid = Uuid::from_u128(7);
        let stamps = location_watch(project.path()).observed.0;

        write_snapshot_files(project.path(), (location, snapshot(0)), &stamps).expect("write copy");
        write_files(project.path(), &[("models/orders.sql", "select 2 as order_id")]);
        write_snapshot_files(project.path(), (location, snapshot(0)), &stamps).expect("write again");

        let copy: PathBuf =
            snapshot_copy(project.path(), (location, snapshot(0))).expect("finished copy");
        let expected: BTreeSet<String> =
            test_case.expected_copied.iter().map(ToString::to_string).collect();
        assert_eq!(file_names(&copy), expected, "{}", test_case.description);
        assert_eq!(
            std::fs::read_to_string(copy.join("models/orders.sql")).expect("copied model"),
            "select 1 as order_id",
            "{}: a written copy stays as published",
            test_case.description
        );
        assert_eq!(
            file_names(&project.path().join(".sqlbuild/snapshots/blobs")).len(),
            test_case.expected_contents,
            "{}",
            test_case.description
        );
        assert_eq!(
            snapshot_copy(project.path(), (location, snapshot(1))),
            None,
            "{}: a snapshot without a copy has none",
            test_case.description
        );
    }
}
