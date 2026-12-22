//! Where a command's verb is, after the options `sqb` itself takes.

use crate::argv::_helpers::table::root_parser;
use dagnet_commands::argv::models::{ActionSpec, Nargs};

/// The index of `command`'s verb: after `sqb`'s own options, such as `--project-dir`, and the value of each that takes one; `None` when it has no verb.
#[must_use]
pub fn verb_position(command: &[String]) -> Option<usize> {
    let mut at: usize = 0;
    while let Some(token) = command.get(at) {
        if !token.starts_with('-') {
            return Some(at);
        }
        at += option_width(token)?;
    }
    None
}

/// How many strings `token`, one of `sqb`'s own options written in full or as a long option's unique abbreviation, takes up: two when its value is the next string; `None` for an option `sqb` itself doesn't take.
fn option_width(token: &str) -> Option<usize> {
    let (name, attached) = token
        .split_once('=')
        .map_or((token, false), |(name, _)| (name, true));
    let mut abbreviated: Vec<&ActionSpec> = Vec::new();
    for action in &root_parser().actions {
        if action.option_strings.iter().any(|option| option == name) {
            abbreviated = vec![action];
            break;
        }
        if name.starts_with("--")
            && action
                .option_strings
                .iter()
                .any(|option| option.starts_with(name))
        {
            abbreviated.push(action);
        }
    }
    let [action] = abbreviated.as_slice() else {
        return None;
    };
    Some(if !attached && action.nargs == Nargs::Single {
        2
    } else {
        1
    })
}
