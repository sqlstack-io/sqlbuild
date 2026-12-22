use crate::cli_text::models::CliStyle;
use crate::init_command::main::init_project_toml::init_project_toml;
use crate::init_command::main::render_init_summary::render_init_summary;
use crate::init_command::tests::test_types::SummaryTestCase;

#[test]
fn given_project_name_when_scaffolding_then_writes_config_and_summary() {
    let test_cases = [SummaryTestCase {
        description: "a plain project",
        project_name: "demo",
        expected_toml_start: "name = \"demo\"\nadapter = \"duckdb\"\ndefault_target = \"dev\"\n\n[connections.developer]\ndatabase = \"demo.duckdb\"\n",
        expected_summary_start: "SQLBuild project created\n\n  Project: demo\n  Config:  sqlbuild_project.toml\n\nNext steps:\n  1. Add sources to sql/sources/\n",
    }];

    for test_case in test_cases {
        assert!(
            init_project_toml(test_case.project_name).starts_with(test_case.expected_toml_start),
            "{}",
            test_case.description
        );
        assert!(
            render_init_summary(test_case.project_name, CliStyle { use_color: false })
                .starts_with(test_case.expected_summary_start),
            "{}",
            test_case.description
        );
    }
}
