//! The settings a local command records, so that a later command naming its run starts from them.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::adhoc::_helpers::planner::{parse, parsed_parts};
use crate::adhoc::constants::{ADHOC_VERBS, COMMAND_DEST};
use crate::argv::models::Value;

/// The run settings `argv` gives, by name, as a server run of the same command records them; flags that are not run settings, such as `--target`, are left out. `None` for a command without run settings, or one that does not parse.
pub fn recorded_settings(argv: &[String]) -> Option<BTreeMap<String, Json>> {
    let parsed = parse(argv).ok()?;
    let Value::Str(verb) = parsed.value(COMMAND_DEST) else {
        return None;
    };
    if !ADHOC_VERBS.contains(&verb.as_str()) {
        return None;
    }
    parsed_parts(&verb, &parsed, true)
        .ok()
        .map(|(_, settings)| settings)
}
