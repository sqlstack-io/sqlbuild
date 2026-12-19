//! `valid_plan_diffs`: whether the model diffs a location sends with its plan can be stored.

use std::collections::BTreeMap;

use crate::plan_reads::models::PlanModelDiff;
use crate::platform::constants::PLAN_DIFF_BYTES;

/// Every diff names its model and has text, and all of them fit the stored bound.
pub fn valid_plan_diffs(diffs: &BTreeMap<String, PlanModelDiff>) -> bool {
    diffs.iter().all(|(model, diff)| {
        !model.trim().is_empty() && (diff.query_diff.is_some() || diff.config_diff.is_some())
    }) && serde_json::to_vec(diffs).is_ok_and(|bytes| bytes.len() <= PLAN_DIFF_BYTES)
}
