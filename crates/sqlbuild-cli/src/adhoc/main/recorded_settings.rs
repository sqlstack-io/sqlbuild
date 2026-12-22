//! The settings a local command records, so that a later command naming its run starts from them.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::adhoc::_helpers::planner::{parse, parsed_parts};
use crate::adhoc::constants::{ADHOC_VERBS, COMMAND_DEST};
use dagnet_commands::argv::models::Value;

/// The run settings `argv` gives, by name, as a server run of the same command records them; flags that are not run settings, such as `--target`, are left out. `None` for a command without run settings; an error for one the ad-hoc grammar can't read.
pub fn recorded_settings(argv: &[String]) -> Result<Option<BTreeMap<String, Json>>, String> {
    let parsed = parse(argv)?;
    let Value::Str(verb) = parsed.value(COMMAND_DEST) else {
        return Ok(None);
    };
    if !ADHOC_VERBS.contains(&verb.as_str()) {
        return Ok(None);
    }
    parsed_parts(&verb, &parsed, true).map(|(_, settings)| Some(settings))
}
