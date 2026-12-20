//! Why a model sink delivers nothing on the target a command runs on.

use std::collections::BTreeMap;

use sqlbuild_model_config::model_sinks::models::ModelSinkEntry;

use crate::compile_driver::models::TargetSinks;
use crate::declared_targets::main::off_target::off_target;
use crate::declared_targets::main::off_target_reason::off_target_reason;

/// The plan action and reason of `entry` when it is off on `target`: `not_on_target` when its `targets` leave `target` out, `disabled` when `configured`'s `[targets.<target>.sinks.<sink>]` table switches it off; `None` when the sink is on.
pub fn sink_off_reason(
    entry: &ModelSinkEntry,
    configured: &BTreeMap<String, TargetSinks>,
    target: Option<&str>,
) -> Option<(&'static str, String)> {
    if let Some(listed) = entry.targets.as_deref()
        && off_target(listed, target)
    {
        return Some(("not_on_target", off_target_reason(listed)));
    }
    let enabled: bool = target
        .and_then(|target| configured.get(target)?.sinks.get(&entry.sink))
        .is_none_or(|sink| sink.enabled);
    (!enabled).then(|| {
        (
            "disabled",
            format!("disabled on {}", target.unwrap_or_default()),
        )
    })
}
