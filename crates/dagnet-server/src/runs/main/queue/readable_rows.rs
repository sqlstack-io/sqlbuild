use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::types::Row;
use serde::de::DeserializeOwned;
/// The rows that decode as `T`. A row that doesn't is left out, for its listing to name and claiming to fail; any other failure is returned.
pub fn readable_rows<T: DeserializeOwned>(rows: Vec<Row>) -> Result<Vec<T>, ControlError> {
    let mut readable: Vec<T> = Vec::with_capacity(rows.len());
    for row in rows {
        match decode_row(row) {
            Ok(value) => readable.push(value),
            Err(ControlError::Invalid(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(readable)
}
