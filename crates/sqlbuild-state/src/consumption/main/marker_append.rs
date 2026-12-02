//! A row that marks an execution without recording inputs: `replaced` or `superseded`.

use crate::consumption::constants::UNKNOWN_VERSION;
use crate::consumption::models::{ConsumptionAppend, NodeKey, RelationKey};

/// The `phase` row `run_id` appends to `execution_id`, with no version or inputs.
pub fn marker_append(
    phase: &str,
    (node, relation): (NodeKey, RelationKey),
    (execution_id, run_id): (&str, &str),
) -> ConsumptionAppend {
    ConsumptionAppend {
        execution_id: execution_id.to_owned(),
        phase: phase.to_owned(),
        run_id: run_id.to_owned(),
        node,
        relation,
        version_hash: UNKNOWN_VERSION.to_owned(),
        input_count: 0,
        input: None,
    }
}
