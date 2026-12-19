use sqlload::project::main::config_schema::config_schema;

use crate::loads::main::run_project_text::run_project_text;
use crate::loads::models::LoadTarget;
use crate::loads::tests::test_types::TargetOptionsTestCase;

/// The SQLLoad target keys a load's project leaves out, each with why: a key SQLLoad adds fails this test until SQLBuild sets it or declares it here, and the docs list each reason.
const UNSET_TARGET_OPTIONS: [(&str, &str); 13] = [
    (
        "database",
        "the session names the database each load writes into",
    ),
    (
        "keep_existing_tables",
        "unsupported: a load writes into an existing table as SQLLoad does by default",
    ),
    ("compat", "a load sets it on its source or tables"),
    ("naming", "a load sets it on its source or tables"),
    ("send", "a load sets it on its source or tables"),
    (
        "json_type",
        "unsupported: DuckDB and MotherDuck json columns load as JSON text",
    ),
    (
        "staging_dir",
        "unsupported: a commit's rows wait in the system's temporary folder",
    ),
    ("compression", "files targets only"),
    ("csv", "files targets only"),
    ("format", "files targets only"),
    ("max_footer_reads", "files targets only"),
    ("path", "files targets only"),
    ("single_file", "files targets only"),
];

#[test]
fn given_the_pinned_sqlload_s_target_keys_when_writing_a_load_s_project_then_each_is_set_or_declared_unset()
 {
    let target = LoadTarget {
        name: "dev".to_owned(),
        session: "sqlbuild_warehouse".to_owned(),
        loader_schema: Some("raw".to_owned()),
    };
    let text: String = run_project_text(None, toml::Table::new(), &target).expect("project text");
    let project: toml::Table = toml::from_str(&text).expect("project TOML");
    let written: Vec<&String> = project["targets"]["dev"]
        .as_table()
        .map(|settings| settings.keys().collect())
        .unwrap_or_default();
    let schema = config_schema();
    let keys: Vec<&String> = schema["$defs"]["TargetConfig"]["properties"]
        .as_object()
        .map(|properties| properties.keys().collect())
        .unwrap_or_default();
    let declared = |key: &str| UNSET_TARGET_OPTIONS.iter().any(|(unset, _)| *unset == key);
    let mut unaccounted: Vec<String> = keys
        .iter()
        .filter(|key| !written.contains(key) && !declared(key))
        .map(|key| format!("{key}: neither set nor declared"))
        .collect();
    unaccounted.extend(
        UNSET_TARGET_OPTIONS
            .iter()
            .filter(|(key, _)| !keys.iter().any(|known| known == key))
            .map(|(key, _)| format!("{key}: declared, but SQLLoad has no such target key")),
    );
    let test_cases = [TargetOptionsTestCase {
        description: "every target key of the pinned SQLLoad is written or declared unset with a reason",
        expected_unaccounted: &[],
    }];
    for test_case in test_cases {
        assert_eq!(
            unaccounted, test_case.expected_unaccounted,
            "{}",
            test_case.description
        );
    }
}
