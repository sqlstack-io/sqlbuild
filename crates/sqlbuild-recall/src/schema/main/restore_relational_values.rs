//! `restore_relational_values`: a stored lifecycle event's payload with the fields `relational_row` left out put back from their columns.

use std::collections::BTreeMap;

use serde_json::Value;
use sqlbuild_core::lifecycle_events::constants::DEFAULT_PRODUCER;

use crate::records::constants::{PROMOTED_INTEGER_FIELDS, PROMOTED_TEXT_FIELDS};
use crate::records::models::RecallValue;
use crate::schema::constants::PAYLOAD_COLUMN;
use crate::schema::models::Table;

/// Promoted columns come only from payload fields, so a column with a value its payload lacks held that field. Restored fields follow the stored ones, so the payload's digest differs from the producer's but is the same on every read.
pub fn restore_relational_values(
    table: Table,
    mut values: BTreeMap<String, RecallValue>,
) -> BTreeMap<String, RecallValue> {
    if table != Table::Events
        || values.get("producer") != Some(&RecallValue::Text(DEFAULT_PRODUCER.to_owned()))
    {
        return values;
    }
    let Some(RecallValue::Text(payload)) = values.get(PAYLOAD_COLUMN) else {
        return values;
    };
    let Ok(Value::Object(mut fields)) = serde_json::from_str::<Value>(payload) else {
        return values;
    };
    let mut restored: bool = false;
    for name in PROMOTED_TEXT_FIELDS.iter().chain(&PROMOTED_INTEGER_FIELDS) {
        if fields.contains_key(*name) {
            continue;
        }
        let field: Value = match values.get(*name) {
            Some(RecallValue::Text(text)) => Value::from(text.clone()),
            Some(RecallValue::Integer(number)) => Value::from(*number),
            _ => continue,
        };
        fields.insert((*name).to_owned(), field);
        restored = true;
    }
    if restored {
        values.insert(
            PAYLOAD_COLUMN.to_owned(),
            RecallValue::Text(Value::Object(fields).to_string()),
        );
    }
    values
}
