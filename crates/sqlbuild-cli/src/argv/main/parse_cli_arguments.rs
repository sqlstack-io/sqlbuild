//! Parse `sqb`'s argv as its `argparse` parser and `parse_cli_invocation` did.

use crate::argv::_helpers::table::root_parser;
use crate::argv::constants::{PARSER_ERROR_EXIT, USAGE_ERROR_EXITS};
use crate::argv::types::SqlArguments;
use dagnet_commands::argv::main::parse_arguments::parse_arguments;
use dagnet_commands::argv::models::{ArgvOutcome, Run, Value};

/// Parse `argv` onto a namespace holding `defaults`; the result, and everything to print.
pub fn parse_cli_arguments(
    argv: &[String],
    defaults: Vec<(String, Value)>,
    run: Run<'_>,
) -> ArgvOutcome {
    let outcome: ArgvOutcome = parse_arguments(
        run,
        (root_parser(), defaults),
        argv,
        |run, parser, known| run.normalized(parser, argv, known),
    );
    let parsed = outcome
        .parsed
        .map_err(|status| match &outcome.usage_failure {
            Some(failure) => USAGE_ERROR_EXITS
                .iter()
                .find(|(prog, _)| *prog == failure.prog)
                .map_or(PARSER_ERROR_EXIT, |(_, code)| *code),
            None => status,
        });
    ArgvOutcome { parsed, ..outcome }
}
