//! Which words of a command line are an option's own value.

use std::collections::BTreeSet;

use crate::argv::_helpers::table::command_parser;
use crate::argv::constants::{LONG_OPTION_PREFIX, OPTIONS_TERMINATOR};
use crate::argv::models::{Nargs, ParserSpec};

/// The indexes of `command`'s words, the verb first, that an option taking one value reads as its value: the word after `--warehouse` or an abbreviation of it, never a value attached with `=` or a word after `--`.
#[must_use]
pub fn option_value_words(command: &[String]) -> BTreeSet<usize> {
    let Some(Ok(parser)) = command.first().map(|verb| command_parser(verb)) else {
        return BTreeSet::new();
    };
    command
        .iter()
        .enumerate()
        .skip(1)
        .take_while(|(_, word)| word.as_str() != OPTIONS_TERMINATOR)
        .filter(|(_, word)| !word.contains('=') && takes_one_value(parser, word))
        .map(|(index, _)| index + 1)
        .collect()
}

/// Whether `word` names, exactly or by an abbreviation only one option shares, an option that takes exactly one value.
fn takes_one_value(parser: &ParserSpec, word: &str) -> bool {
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
        return false;
    };
    parser
        .actions
        .get(action)
        .is_some_and(|action| matches!(action.nargs, Nargs::Single | Nargs::Optional))
}
