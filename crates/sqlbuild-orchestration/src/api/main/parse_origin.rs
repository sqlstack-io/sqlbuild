//! Browser authentication and CLI handoffs share one strict HTTPS origin contract.

use dagnet_server::api::main::transport::parse_origin_with::parse_origin_with;
use dagnet_store::store::errors::ControlError;

pub fn parse_origin(value: &str, mechanism: &str) -> Result<String, ControlError> {
    parse_origin_with(value, mechanism, false)
}
