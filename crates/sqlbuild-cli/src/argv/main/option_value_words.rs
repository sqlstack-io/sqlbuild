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
        .filter(|(_, word)| {
            !word.contains('=')
                && matches!(
                    option_nargs(parser, word),
                    Some(Nargs::Single | Nargs::Optional)
                )
        })
        .map(|(index, _)| index + 1)
        .collect()
}

/// Whether the option at `command[index]` reads nothing after itself: its value is attached with `=`, or it takes no value or only an attached one.
#[must_use]
pub fn reads_no_next_word(command: &[String], index: usize) -> bool {
    let Some(word) = command.get(index) else {
        return false;
    };
    let Some(Ok(parser)) = command.first().map(|verb| command_parser(verb)) else {
        return false;
    };
    word.contains('=')
        || matches!(
            option_nargs(parser, word),
            Some(Nargs::Zero | Nargs::Attached)
        )
}

/// How many values the option `word` names takes, exactly or by an abbreviation only one option shares.
fn option_nargs(parser: &ParserSpec, word: &str) -> Option<Nargs> {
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
