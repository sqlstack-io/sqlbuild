//! A custom role's stored effective grants.

use serde_json::Value;

use crate::access::models::RoleGrant;
use crate::access::types::AccessAction;
use dagnet_store::store::errors::ControlError;

pub fn decode_grants<A: AccessAction>(value: &Value) -> Result<Vec<RoleGrant<A>>, ControlError> {
    serde_json::from_str(value.as_str().unwrap_or("[]"))
        .map_err(|error| ControlError::Schema(format!("effective role grants: {error}")))
}
