//! Whether an option on a command line reads the word after it.

use crate::argv::_helpers::table::{command_parser, option_nargs};
use dagnet_commands::argv::models::Nargs;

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
