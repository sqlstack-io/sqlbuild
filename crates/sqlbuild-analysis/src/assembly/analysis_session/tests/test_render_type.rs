use crate::assembly::analysis_session::tests::helpers::rendered_snowflake_cast;
use crate::assembly::analysis_session::tests::test_types::RenderTypeTestCase;

#[test]
fn given_snowflake_casts_when_rendering_their_types_then_user_types_render_as_custom() {
    let test_cases = [
        RenderTypeTestCase {
            description: "a quoted user type renders as CUSTOM, as SQLBabel 0.58 tagged it",
            cast_sql: "CAST(a AS \"MyType\")",
            expected_rendered: Some("CUSTOM"),
        },
        RenderTypeTestCase {
            description: "a user type with arguments renders as CUSTOM, as SQLBabel 0.58 tagged it",
            cast_sql: "CAST(b AS my_type(5))",
            expected_rendered: Some("CUSTOM"),
        },
        RenderTypeTestCase {
            description: "a built-in type keeps its name and length",
            cast_sql: "CAST(c AS VARCHAR(10))",
            expected_rendered: Some("VARCHAR(10)"),
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            rendered_snowflake_cast(test_case.cast_sql).as_deref(),
            test_case.expected_rendered,
            "{}",
            test_case.description
        );
    }
}
