//! The host command table, `argparse` vocabulary and the post-parse rules' names.

/// `argparse.SUPPRESS` as a destination.
pub(crate) const SUPPRESS_DEST: &str = "==SUPPRESS==";
/// The placeholder of the installed version in the `--version` text.
pub(crate) const VERSION_PLACEHOLDER: &str = "{version}";
pub(crate) const PREFIX_CHARS: char = '-';
pub(crate) const OPTIONS_TERMINATOR: &str = "--";
pub(crate) const USAGE_PREFIX: &str = "usage: ";
/// `ArgumentParser.error`'s coded prefix and its `CliStyle.error_strong` colours.
pub(crate) const ERROR_PREFIX: &str = "error[C900]:";
pub(crate) const ERROR_STRONG_STYLE: &str = "\u{1b}[38;5;167m\u{1b}[1m";
pub(crate) const STYLE_RESET: &str = "\u{1b}[0m";
pub(crate) const HELP_EXIT: i64 = 0;
pub(crate) const INDENT_INCREMENT: i64 = 2;
pub(crate) const MAX_HELP_POSITION: i64 = 24;
pub(crate) const MINIMUM_TEXT_WIDTH: i64 = 11;
/// `_long_break_matcher` folds longer runs of newlines into this many.
pub(crate) const MAXIMUM_BLANK_RUN: usize = 2;

pub(crate) const PATH_CONVERTER: &str = "Path";
