//! Generate the HTTP contract from the request/response types used by the actual endpoints: the control plane's, SQLBuild's warehouse endpoints and the shared error body.

use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};

use crate::api::constants::{PASSWORD_COOKIE, PASSWORD_CSRF_HEADER, PROXY_USER_HEADER};
use crate::api::models::{ControlApi, WarehouseApi};
use dagnet_api::api::models::ControlContract;

#[must_use]
pub fn openapi_document() -> utoipa::openapi::OpenApi {
    let mut document = ControlApi::openapi();
    document.merge(dagnet_server::api::models::HealthContract::openapi());
    document.merge(dagnet_server::api::models::LoginContract::for_host(
        PASSWORD_CSRF_HEADER,
        "sqb login",
    ));
    document.merge(WarehouseApi::openapi());
    document.merge(ControlContract::with_csrf_header(PASSWORD_CSRF_HEADER));
    document
        .components
        .get_or_insert_with(Default::default)
        .add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
        );
    document
        .components
        .get_or_insert_with(Default::default)
        .add_security_scheme(
        "serviceKey",
        SecurityScheme::Http(
            HttpBuilder::new()
                .scheme(HttpAuthScheme::Bearer)
                .description(Some(
                    "A service account key, sqbk_…, from sqb admin create-service-account or the \
                         Service accounts tab. Accepted on any listen address.",
                ))
                .build(),
        ),
    );
    document
        .components
        .get_or_insert_with(Default::default)
        .add_security_scheme(
            "session",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(PASSWORD_COOKIE))),
        );
    document
        .components
        .get_or_insert_with(Default::default)
        .add_security_scheme(
            "cliSession",
            SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
                "Authorization",
                "Session <credential> from sqb login; never combine with Cookie. Writes also require x-sqb-csrf.",
            ))),
        );
    document
        .components
        .get_or_insert_with(Default::default)
        .add_security_scheme(
            "proxy",
            SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
                PROXY_USER_HEADER,
                "Upstream-replaced subject; only accepted from explicitly configured socket peers",
            ))),
        );
    document
}
