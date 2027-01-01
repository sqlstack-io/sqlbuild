use crate::loads::main::yaml_line::yaml_line;
use crate::loads::tests::test_types::YamlLineTestCase;

const SOURCES_FILE: &str = "load:\n  name: shop\n  kind: postgres\n  tables:\n    public.orders:\n      unique_key: id\nsources:\n  - name: shop__orders\n";
const LOADS_FILE: &str = "load_defaults:\n  kind: files\n  format: parquet\nloads:\n  - name: orders\n    path: orders/\n  - name: tickets\n    format: csv\n";

#[test]
fn given_a_setting_path_when_finding_its_line_then_the_deepest_written_key_is_found() {
    let test_cases = [
        YamlLineTestCase {
            description: "a nested table setting",
            contents: SOURCES_FILE,
            position: None,
            path: &["tables", "public.orders", "unique_key"],
            expected_line: Some(6),
        },
        YamlLineTestCase {
            description: "a setting the file doesn't write points at its nearest written parent",
            contents: SOURCES_FILE,
            position: None,
            path: &["tables", "public.orders", "cursor"],
            expected_line: Some(5),
        },
        YamlLineTestCase {
            description: "no path points at the load",
            contents: SOURCES_FILE,
            position: None,
            path: &[],
            expected_line: Some(1),
        },
        YamlLineTestCase {
            description: "a listed load's own setting",
            contents: LOADS_FILE,
            position: Some(1),
            path: &["format"],
            expected_line: Some(8),
        },
        YamlLineTestCase {
            description: "a setting a listed load takes from load_defaults points at the default",
            contents: LOADS_FILE,
            position: Some(0),
            path: &["format"],
            expected_line: Some(3),
        },
        YamlLineTestCase {
            description: "a setting neither writes points at the listed load",
            contents: LOADS_FILE,
            position: Some(1),
            path: &["cursor_column"],
            expected_line: Some(7),
        },
        YamlLineTestCase {
            description: "a load: file's settings aren't read from load_defaults",
            contents: LOADS_FILE,
            position: None,
            path: &["format"],
            expected_line: None,
        },
    ];
    for test_case in test_cases {
        let path: Vec<String> = test_case
            .path
            .iter()
            .map(|segment| (*segment).to_owned())
            .collect();
        assert_eq!(
            yaml_line(test_case.contents, (test_case.position, &path))
                .map_err(|error| error.message),
            Ok(test_case.expected_line),
            "{}",
            test_case.description
        );
    }
}
