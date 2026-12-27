//! Decode the compressed documents selected alongside a snapshot's owner.

use std::collections::BTreeMap;

use serde_json::Value;

use dagnet_server::snapshots::main::read_bodies::read_bodies;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::types::Row;

pub(crate) fn decode_documents(rows: Vec<Row>) -> Result<BTreeMap<String, Value>, ControlError> {
    read_bodies(rows, "kind")
}
