//! A location that checks in but can't get its next generation number reports a failed load at the third failure in a row, once per streak.

use sqlbuild_orchestration::platform::models::LocationHealth;

use crate::native_commands::_helpers::location::lookup_failure::lookup_failure_health;
use crate::native_commands::tests::test_types::LookupFailureHealthTestCase;
use dagnet_commands::location::models::GenerationLookups;

#[test]
fn given_a_reported_lookup_failure_when_built_then_it_is_a_failed_load_of_the_next_generation() {
    let test_cases = [
        LookupFailureHealthTestCase {
            description: "after generation 4, the location can't load 5",
            answered: Some(4),
            expected_generation: 5,
        },
        LookupFailureHealthTestCase {
            description: "before any generation, it can't load the first",
            answered: None,
            expected_generation: 1,
        },
    ];
    for test_case in test_cases {
        let mut lookups = GenerationLookups::default();
        test_case
            .answered
            .into_iter()
            .for_each(|generation| lookups.answered(generation));
        assert_eq!(
            lookup_failure_health(
                lookups,
                "timed out".into(),
                (Some("9c4b2d1".into()), Some("sha256:9c4b2d18e07f".into()))
            ),
            LocationHealth::CompileFailed {
                generation: test_case.expected_generation,
                rules: None,
                error: Some("timed out".into()),
                git_revision: Some("9c4b2d1".into()),
                image_id: Some("sha256:9c4b2d18e07f".into()),
            },
            "{}: a failed load of the commit and image the location runs, which the server reads as falling_back",
            test_case.description
        );
    }
}
