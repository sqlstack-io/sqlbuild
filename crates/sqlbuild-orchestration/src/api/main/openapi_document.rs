//! Register the host's endpoints on the shared server contract.
use crate::api::constants::LOGIN_PAGE;
use crate::api::models::{ControlApi, WarehouseApi};
use utoipa::OpenApi;

#[must_use]
pub fn openapi_document() -> utoipa::openapi::OpenApi {
    dagnet_server::api::main::transport::openapi_document::openapi_document(
        LOGIN_PAGE,
        ControlApi::openapi(),
        WarehouseApi::openapi(),
    )
}
