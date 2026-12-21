//! Each section of `server.toml`; a flag given on the command line overrides the file.

use dagnet_cli::server_config::models::{OutputSection, RetentionSection, ServerSection};

use dagnet_server::api::models::OidcAuthentication;
use dagnet_server::api::models::TrustedProxyAuthentication;

use dagnet_server::launchers::models::Launchers;

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ServerConfig {
    #[serde(default)]
    pub(crate) server: ServerSection,
    #[serde(default)]
    pub(crate) retention: RetentionSection,
    #[serde(default)]
    pub(crate) output: OutputSection,
    pub(crate) oidc: Option<OidcAuthentication>,
    pub(crate) trusted_proxy: Option<TrustedProxyAuthentication>,
    #[serde(default)]
    pub(crate) launchers: Launchers,
}
