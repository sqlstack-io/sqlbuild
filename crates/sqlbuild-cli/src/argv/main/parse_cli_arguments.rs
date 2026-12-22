//! Parse `sqb`'s argv as its `argparse` parser and `parse_cli_invocation` did.

use std::collections::BTreeSet;

use crate::argv::_helpers::table::root_parser;
use crate::argv::constants::{PARSER_ERROR_EXIT, USAGE_ERROR_EXITS};
use crate::argv::types::SqlArguments;
use dagnet_commands::argv::models::Run;
use dagnet_commands::argv::models::{ArgvOutcome, ArgvSettings, Namespace, ParserSpec, Value};
use dagnet_commands::argv::types::ArgvHost;

/// Parse `argv` onto a namespace holding `defaults`; the result, and everything to print.
pub fn parse_cli_arguments(
    argv: &[String],
    defaults: Vec<(String, Value)>,
    settings: ArgvSettings,
    host: &mut dyn ArgvHost,
) -> ArgvOutcome {
    let parser: &ParserSpec = root_parser();
    let mut run: Run<'_> = Run {
        settings: &settings,
        host,
        writes: Vec::new(),
        command_prog: None,
        usage_failure: None,
        given: BTreeSet::new(),
    };
    let namespace: Namespace = Namespace {
        entries: defaults,
        unrecognized: None,
    };
    let parsed: Result<Namespace, i64> = run
        .parse_known_args(parser, argv.to_vec(), namespace)
        .and_then(|known| run.normalized(parser, known))
        .map_err(|exit| match &run.usage_failure {
            Some(failure) => USAGE_ERROR_EXITS
                .iter()
                .find(|(prog, _)| *prog == failure.prog)
                .map_or(PARSER_ERROR_EXIT, |(_, code)| *code),
            None => exit.0,
        });
    ArgvOutcome {
        writes: run.writes,
        parsed,
        usage_failure: run.usage_failure,
        given: run.given,
    }
}
