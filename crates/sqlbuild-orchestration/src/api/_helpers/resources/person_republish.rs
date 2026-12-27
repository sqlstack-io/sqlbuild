//! A person, a script with their session, or anyone where the server opens anonymous republish, asks a location to publish again and reads back its sets.

use uuid::Uuid;

use crate::platform::main::work::read_republish::read_republish;
use crate::platform::main::work::request_republish::request_republish;
use dagnet_server::discovered_sets::models::DiscoveredReadback;
use dagnet_server::platform::models::{PersonWorkRequest, RepublishStatus};

use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(get, path = "/api/control/locations/{location_id}/targets/{target}/discovered",
    operation_id = "readDiscovered",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = Option<DiscoveredReadback>), (status = 401, description = "Session rejected"),
        (status = 403, body = dagnet_api::api::models::ApiErrorBody)), security(("session" = []), ("cliSession" = [])))]
fn _schema_discovered() {}

impl dagnet_server::api::types::RepublishHost for crate::platform::models::LocationWorkRecord {
    async fn request_republish(
        store: &ControlStore,
        caller: (&AuditContext, Option<Uuid>),
        scope: (Uuid, &str),
        request: &PersonWorkRequest,
    ) -> Result<bool, dagnet_store::store::errors::ControlError> {
        request_republish(store, caller, scope, request).await
    }
    async fn read_republish(
        store: &ControlStore,
        caller: (&AuditContext, Option<Uuid>),
        scope: (Uuid, &str, Uuid),
        wait: u64,
    ) -> Result<Option<RepublishStatus>, dagnet_store::store::errors::ControlError> {
        read_republish(store, caller, scope, wait).await
    }
}
