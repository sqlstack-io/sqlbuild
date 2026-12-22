//! The embedded `sqb` command table, read once into parser specs.

use crate::argv::constants::{
    COMMAND_TABLE, DBT_COMMAND_PLACEHOLDER, DBT_EXECUTION_TABLE, LONG_OPTION_PREFIX,
};
use dagnet_commands::argv::main::read_table::read_table;
use dagnet_commands::argv::models::{Nargs, ParserSpec};
use std::collections::BTreeSet;
use std::sync::OnceLock;

use serde_json::Value as Json;

static ROOT: OnceLock<ParserSpec> = OnceLock::new();
static DBT_EXECUTION: OnceLock<ParserSpec> = OnceLock::new();

/// The root `sqb` parser.
pub(crate) fn root_parser() -> &'static ParserSpec {
    ROOT.get_or_init(|| {
        let table: Json = serde_json::from_str(COMMAND_TABLE).unwrap_or(Json::Null);
        read_table(&table)
    })
}

/// One `sqb` subcommand's parser, such as `build` or `plan`.
pub(crate) fn command_parser(command: &str) -> Result<&'static ParserSpec, String> {
    root_parser()
        .actions
        .iter()
        .flat_map(|action| &action.parsers)
        .find(|(name, _)| name == command)
        .map(|(_, parser)| parser)
        .ok_or_else(|| format!("{command} command is unavailable"))
}

/// The `sqb dbt <command>` execution parser with the command named in its texts.
pub(crate) fn dbt_execution_parser(command: &str) -> ParserSpec {
    let mut parser: ParserSpec = DBT_EXECUTION
        .get_or_init(|| {
            let table: Json = serde_json::from_str(DBT_EXECUTION_TABLE).unwrap_or(Json::Null);
            read_table(&table)
        })
        .clone();
    parser.prog = parser.prog.replace(DBT_COMMAND_PLACEHOLDER, command);
    parser.description = parser
        .description
        .map(|description| description.replace(DBT_COMMAND_PLACEHOLDER, command));
    parser
}
/// How many values the option `word` names takes, exactly or by an abbreviation only one option shares.
pub(crate) fn option_nargs(parser: &ParserSpec, word: &str) -> Option<Nargs> {
    let actions: BTreeSet<usize> = match parser.option_index.get(word) {
        Some(action) => BTreeSet::from([*action]),
        None if word.len() > LONG_OPTION_PREFIX.len() && word.starts_with(LONG_OPTION_PREFIX) => {
            parser
                .option_actions
                .iter()
                .filter(|(option, _)| option.starts_with(word))
                .map(|(_, action)| *action)
                .collect()
        }
        None => BTreeSet::new(),
    };
    let [action] = actions.into_iter().collect::<Vec<usize>>()[..] else {
        return None;
    };
    parser.actions.get(action).map(|action| action.nargs)
}
