//! The host applies its person authentication middleware to these routes.

use axum::routing::{get, post, put};
use axum::{Extension, Router};

use crate::api::_helpers::{administrators, person_preferences, service_accounts};
use crate::api::models::ServiceKeyPrefix;
use dagnet_auth::access::types::AccessAction;
use dagnet_store::store::models::ControlStore;

pub fn access_routes<A: AccessAction + Send + Sync>(
    key_prefix: &'static str,
) -> Router<ControlStore> {
    Router::new()
        .route(
            "/api/control/preferences/{key}",
            put(person_preferences::set),
        )
        .route(
            "/api/admin/people/{principal_id}",
            post(administrators::change::<A>),
        )
        .route("/api/admin/people", get(administrators::people::<A>))
        .route(
            "/api/admin/service-accounts",
            get(service_accounts::list::<A>).post(service_accounts::create::<A>),
        )
        .route(
            "/api/admin/service-accounts/{principal_id}/keys",
            post(service_accounts::rotate::<A>),
        )
        .route(
            "/api/admin/service-accounts/{principal_id}/keys/{key_id}/revoke",
            post(service_accounts::revoke::<A>),
        )
        .route(
            "/api/admin/service-accounts/{principal_id}/disabled",
            post(service_accounts::disable::<A>),
        )
        .route(
            "/api/admin/service-accounts/{principal_id}/role",
            post(service_accounts::role::<A>),
        )
        .route(
            "/api/admin/roles",
            post(administrators::assign::<A>).get(administrators::holdings::<A>),
        )
        .layer(Extension(ServiceKeyPrefix(key_prefix)))
}
