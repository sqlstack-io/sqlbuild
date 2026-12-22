//! The selectors of a command that starts from the settings of a past run it selects from.

use crate::adhoc::_helpers::planner::{parse, texts};
use crate::adhoc::constants::INHERIT_DEST;
use dagnet_commands::argv::models::Value;

/// `argv`'s `--select` and positional selectors when its command takes a past run's settings, empty when it passes `--no-inherit` or doesn't take them; an error when the ad-hoc grammar can't read it.
pub fn inheriting_selectors(argv: &[String]) -> Result<Vec<String>, String> {
    let parsed = parse(argv)?;
    if parsed.value(INHERIT_DEST) != Value::Bool(true) {
        return Ok(Vec::new());
    }
    let mut selectors: Vec<String> = texts(&parsed.value("select"));
    selectors.extend(texts(&parsed.value("positional_select")));
    Ok(selectors)
}
