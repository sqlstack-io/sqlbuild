//! Which words of a command line are an option's own value.

use std::collections::BTreeSet;

use crate::argv::_helpers::table::{command_parser, option_nargs};
use crate::argv::constants::OPTIONS_TERMINATOR;
use dagnet_commands::argv::models::Nargs;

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
