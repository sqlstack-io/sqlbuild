//! The run settings a command gives, whatever its verb, as a recorded run's settings name them.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::adhoc::_helpers::planner::{parse, parsed_parts};

/// The run settings `argv` gives as `verb` takes them, by name; flags that are not run settings, such as `--target`, are left out. An error for a command the ad-hoc grammar can't read.
pub fn run_settings(verb: &str, argv: &[String]) -> Result<BTreeMap<String, Json>, String> {
    parsed_parts(verb, &parse(argv)?, true).map(|(_, settings)| settings)
}
