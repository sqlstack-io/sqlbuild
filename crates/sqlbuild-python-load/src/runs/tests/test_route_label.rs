use sqlload::routing::models::{FileFormat, FileSet, Route, Step, Store};

use crate::runs::_helpers::tables::route_label;
use crate::runs::constants::{IN_PLACE_ROUTE, LOADER_ROUTE};
use crate::runs::tests::test_types::RouteLabelTestCase;

/// Parquet files under `store`.
fn files(store: Store) -> FileSet {
    FileSet {
        store,
        format: FileFormat::Parquet,
    }
}

#[test]
fn given_a_planned_route_when_labelling_how_its_rows_move_then_only_files_the_destination_reads_where_they_lie_are_in_place()
 {
    let lake = || files(Store::ObjectStore("s3://lake/src/".to_owned()));
    let stage = || files(Store::InternalStage("@~".to_owned()));
    let test_cases = [
        RouteLabelTestCase {
            description: "the destination reads the files where they lie: in place",
            steps: vec![Step::UseFiles(lake()), Step::DestinationPulls(lake())],
            expected_label: Some(IN_PLACE_ROUTE),
        },
        RouteLabelTestCase {
            description: "copy_to_internal_stage: the loader downloads and uploads every file, so not in place",
            steps: vec![
                Step::UseFiles(lake()),
                Step::CopyFiles(Store::InternalStage("@~".to_owned())),
                Step::DestinationPulls(stage()),
            ],
            expected_label: Some(LOADER_ROUTE),
        },
        RouteLabelTestCase {
            description: "the loader reads the files and stages their rows: through the loader",
            steps: vec![
                Step::UseFiles(lake()),
                Step::FileReader(FileFormat::Parquet),
                Step::DestinationPulls(stage()),
            ],
            expected_label: Some(LOADER_ROUTE),
        },
        RouteLabelTestCase {
            description: "a table without files gets no label",
            steps: vec![Step::DestinationSelects],
            expected_label: None,
        },
    ];
    for test_case in test_cases {
        let route = Route {
            steps: test_case.steps,
            reason: String::new(),
        };
        assert_eq!(
            route_label(&route),
            test_case.expected_label,
            "{}",
            test_case.description
        );
    }
}
