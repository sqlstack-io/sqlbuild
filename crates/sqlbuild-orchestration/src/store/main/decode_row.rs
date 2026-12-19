//! Decode driver-neutral typed records through the store's shared row contract.

use serde::de::{DeserializeOwned, value::MapDeserializer};

use crate::store::errors::ControlError;
use crate::store::types::Row;

pub(crate) fn decode_row<T: DeserializeOwned>(row: Row) -> Result<T, ControlError> {
    T::deserialize(MapDeserializer::<_, serde_json::Error>::new(
        row.into_iter(),
    ))
    .map_err(|error| ControlError::Invalid(error.to_string()))
}
