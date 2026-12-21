//! Assemble the host's HTTP contract with the server's routes and security schemes.
use crate::api::models::{LoginContract, LoginPage, ServerContract};
use dagnet_api::api::models::ControlContract;
use utoipa::OpenApi;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};

#[must_use]
pub fn openapi_document(
    page: LoginPage,
    mut document: utoipa::openapi::OpenApi,
    extensions: utoipa::openapi::OpenApi,
) -> utoipa::openapi::OpenApi {
    let browser = page.browser;
    let login = format!("{} login", page.command);
    document.merge(ServerContract::openapi());
    document.merge(LoginContract::for_host(browser.csrf_header, &login));
    document.merge(extensions);
    document.merge(ControlContract::with_csrf_header(browser.csrf_header));
    let components = document.components.get_or_insert_with(Default::default);
    components.add_security_scheme(
        "bearer",
        SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
    );
    components.add_security_scheme(
        "serviceKey",
        SecurityScheme::Http(
            HttpBuilder::new()
                .scheme(HttpAuthScheme::Bearer)
                .description(Some(format!(
                    "A service account key, {}…, from {} admin create-service-account or the \
                         Service accounts tab. Accepted on any listen address.",
                    browser.key_prefix, page.command
                )))
                .build(),
        ),
    );
    components.add_security_scheme(
        "session",
        SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(browser.session_cookie))),
    );
    components
        .add_security_scheme(
            "cliSession",
            SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
                "Authorization",
                &format!("Session <credential> from {login}; never combine with Cookie. Writes also require {}.", browser.csrf_header),
            ))),
        );
    components.add_security_scheme(
        "proxy",
        SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
            page.username_header,
            "Upstream-replaced subject; only accepted from explicitly configured socket peers",
        ))),
    );
    document
}
