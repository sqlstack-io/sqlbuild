//! Parse a scenario file header; Python builds the scenario from the parsed values.

use crate::_helpers::header_syntax::header_position;
use crate::_helpers::statement_headers::{StatementHeader, parse_statement_header};
use crate::models::{DiscoveryFailure, FailureKind};
use crate::sql_tests::models::{DiscoveredScenarioFile, SqlTestFileOptions};
use dagnet_core::text::main::python_cleandoc::python_cleandoc;
use sqlbuild_sqltext::compiler::main::statement_header_matching::match_statement_header;

const SCENARIO_KEYWORD: &str = "SCENARIO";
const SCENARIO_STATEMENT: &str = "SCENARIO()";

pub(crate) fn parse_scenario_file(
    file_path: &str,
    contents: String,
    options: &SqlTestFileOptions,
) -> Result<DiscoveredScenarioFile, DiscoveryFailure> {
    let Some((header_start, header_end, sql_start)) =
        match_statement_header(&contents, 0, SCENARIO_KEYWORD)
    else {
        return Err(DiscoveryFailure::new(
            FailureKind::SqlScenario,
            format!(
                "SQL scenario '{file_path}' must start with a SCENARIO() header as the first \
                 non-whitespace content"
            ),
        ));
    };
    let header_values = parse_statement_header(
        &StatementHeader {
            kind: FailureKind::SqlScenario,
            statement_name: SCENARIO_KEYWORD,
            statement: SCENARIO_STATEMENT,
            file_path,
            supported_keys: &options.scenario_keys,
        },
        &contents[header_start..header_end],
        header_position(&contents, header_start),
    )?;
    let sql_body: String = python_cleandoc(&contents[sql_start..]);
    let span_start: usize = contents[..sql_start].chars().count();
    let body_span: (usize, usize) = (
        span_start,
        span_start + contents[sql_start..].chars().count(),
    );
    Ok(DiscoveredScenarioFile {
        contents,
        header_values,
        sql_body,
        body_span,
    })
}
